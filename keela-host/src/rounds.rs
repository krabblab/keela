//! The rounds of a `parallel for`.
//!
//! Each thread has an instance of the program of its own. The values are shared, which is safe
//! because none ever changes.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use wasmtime::{AsContextMut, Instance, Linker, RootScope, Store, Table, TypedFunc};

use crate::operations::{MODULE, items};
use crate::program::STACK_BYTES;
use crate::state::{Host, Outcome, Ref, Shared, State, hold, list, reserve, take, wrong};
use crate::stop::Stop;
use crate::value::Value;

/// The name of the table with every function that has a number.
const FUNCTIONS: &str = "functions";

/// One round: takes what is around the loop and the item, and gives a value unless it went on early.
type Round = TypedFunc<(Ref, Ref), Ref>;

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(
        MODULE,
        "parallel",
        |mut host: Host<'_>, function: u32, around: Ref, over: Ref| {
            let (around, items) = (take(&host, around)?, items(&host, over)?);
            let shared = host.data().shared.clone();

            // The list of results takes as much as the one that is gone through.
            reserve(&mut host, 2 * items.len() * size_of::<Value>())?;

            let more = if items.len() > 1 { take_threads(&shared, items.len() - 1) } else { 0 };

            let given = if more > 0 {
                let given = at_the_same_time(&shared, function, &around, &items, more);

                *shared.threads.lock().unwrap_or_else(PoisonError::into_inner) += more;
                given?
            } else {
                one_after_the_other(&mut host, function, &around, items)?
            };

            let given = list(&mut host, given)?;

            hold(&mut host, given)
        },
    )?;

    Ok(())
}

/// Takes as many threads as there are, up to a number. Loops inside of loops share them, and one
/// that gets none runs its rounds itself.
fn take_threads(shared: &Shared, wanted: usize) -> usize {
    if shared.counts {
        return 0;
    }

    let mut left = shared.threads.lock().unwrap_or_else(PoisonError::into_inner);
    let taken = wanted.min(*left);

    *left -= taken;

    taken
}

fn one_after_the_other(
    host: &mut Host<'_>,
    function: u32,
    around: &Value,
    items: Vec<Value>,
) -> Outcome<Vec<Value>> {
    let table = host.get_export(FUNCTIONS).and_then(wasmtime::Extern::into_table);
    let round = find(host, table, function)?;
    let mut given = Vec::new();

    for item in items {
        given.extend(run(host, &round, around, item)?);
    }

    Ok(given)
}

fn at_the_same_time(
    shared: &Arc<Shared>,
    function: u32,
    around: &Value,
    items: &[Value],
    threads: usize,
) -> Outcome<Vec<Value>> {
    let next = AtomicUsize::new(0);
    let given = Mutex::new(Vec::new());

    // Of several that stop, the first one in the order of the items counts.
    let stopped: Mutex<Option<(usize, Stop)>> = Mutex::new(None);

    let work = || {
        let stop = |index, error: &wasmtime::Error| {
            let stop = Stop::of(error, &shared.image);
            let mut stopped = stopped.lock().unwrap_or_else(PoisonError::into_inner);

            next.store(items.len(), Ordering::Relaxed);

            if stopped.as_ref().is_none_or(|(before, _)| index < *before) {
                *stopped = Some((index, stop));
            }
        };

        let (mut store, round) = match start(shared, function) {
            Ok(started) => started,
            Err(error) => return stop(items.len(), &error),
        };

        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);

            let Some(item) = items.get(index) else {
                return;
            };

            match run(&mut store, &round, around, item.clone()) {
                Ok(Some(value)) => {
                    given.lock().unwrap_or_else(PoisonError::into_inner).push((index, value));
                }

                Ok(None) => {}
                Err(error) => return stop(index, &error),
            }
        }
    };

    thread::scope(|scope| {
        // This thread waits, because its own stack may be nearly used up.
        for _ in 0..=threads {
            let started = thread::Builder::new().stack_size(STACK_BYTES).spawn_scoped(scope, work);

            // Whoever did start does all of the work.
            if let Err(error) = started {
                let error = wrong(&format!("no thread could start: {error}"));

                stopped
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get_or_insert((usize::MAX, Stop::of(&error, &shared.image)));
            }
        }
    });

    if let Some((_, stop)) = stopped.into_inner().unwrap_or_else(PoisonError::into_inner) {
        return Err(wasmtime::Error::new(stop));
    }

    let mut given = given.into_inner().unwrap_or_else(PoisonError::into_inner);

    given.sort_by_key(|(index, _)| *index);

    Ok(given.into_iter().map(|(_, value)| value).collect())
}

fn start(shared: &Arc<Shared>, function: u32) -> Outcome<(Store<State>, Round)> {
    let mut store = Store::new(shared.module.engine(), State::new(shared.clone()));
    let linker = shared.linker.get().ok_or_else(|| wrong("nothing is linked"))?;
    let instance: Instance = linker.instantiate(&mut store, &shared.module)?;
    let table = instance.get_table(&mut store, FUNCTIONS);
    let round = find(&mut store, table, function)?;

    Ok((store, round))
}

fn find(
    store: &mut impl AsContextMut<Data = State>,
    table: Option<Table>,
    function: u32,
) -> Outcome<Round> {
    let found = table.and_then(|table| table.get(&mut *store, u64::from(function)));

    let Some(wasmtime::Ref::Func(Some(found))) = found else {
        return Err(wrong("a round is missing"));
    };

    found.typed(store)
}

fn run(
    store: &mut impl AsContextMut<Data = State>,
    round: &Round,
    around: &Value,
    item: Value,
) -> Outcome<Option<Value>> {
    // Without a scope, everything that a round gives would be held until the loop ends.
    let mut scope = RootScope::new(store);
    let around = hold(&mut scope, around.clone())?;
    let item = hold(&mut scope, item)?;
    let given = round.call(&mut scope, (around, item))?;

    if given.is_none() {
        return Ok(None);
    }

    take(&scope, given).map(Some)
}
