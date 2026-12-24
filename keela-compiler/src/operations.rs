//! What the runtime offers to a program, as `keela-host` defines it. A test makes sure that both
//! agree.

use wasm_encoder::ValType::{self, I32, I64};

const REF: ValType = ValType::EXTERNREF;

macro_rules! operations {
    ($($variant:ident $name:literal ($($takes:ident),*) $(-> $gives:ident)?;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Operation { $($variant,)+ }

        impl Operation {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)+ }
            }

            /// What it takes and gives.
            pub fn signature(self) -> (&'static [ValType], &'static [ValType]) {
                match self { $(Self::$variant => (&[$($takes),*], &[$($gives)?]),)+ }
            }
        }
    };
}

operations! {
    Literal "literal" (I32) -> REF;
    Int "int" (I64) -> REF;
    Bool "bool" (I32) -> REF;
    Choice "choice" (I32, I32) -> REF;
    Function "function" (I32) -> REF;
    Push "push" (REF);
    PushInt "push_int" (I64);
    PushBool "push_bool" (I32);
    PushChoice "push_choice" (I32, I32);
    AsInt "as_int" (REF) -> I64;
    AsWord "as_word" (REF) -> I32;

    Some "some" (REF) -> REF;
    Ok "ok" (REF) -> REF;
    Failed "failed" (REF, REF) -> REF;
    Holds "holds" (REF) -> I32;
    Inside "inside" (REF) -> REF;
    InsideInt "inside_int" (REF) -> I64;
    InsideWord "inside_word" (REF) -> I32;
    Equal "equal" (REF, REF) -> I32;
    Fit "fit" (REF, I32, REF) -> REF;

    Record "record" (I32, I32, I32) -> REF;
    With "with" (REF, I32, I32) -> REF;
    Field "field" (REF, I32) -> REF;
    FieldInt "field_int" (REF, I32) -> I64;
    FieldWord "field_word" (REF, I32) -> I32;
    Block "block" (REF, REF, I32, I32) -> REF;
    WithBlock "with_block" (REF, I32, I32) -> REF;

    Print "print" (REF);
    FilesRead "files_read" (REF, REF) -> REF;
    FilesWrite "files_write" (REF, REF, REF) -> REF;
    FilesList "files_list" (REF, REF) -> REF;
    FilesRemove "files_remove" (REF, REF) -> REF;
    CommandsRun "commands_run" (REF, REF, REF, REF) -> REF;
    CommandsAttempt "commands_attempt" (REF, REF, REF, REF) -> REF;
    HttpGet "http_get" (REF, REF, REF, REF) -> REF;
    HttpPost "http_post" (REF, REF, REF, REF, REF) -> REF;
    HttpSend "http_send" (REF, REF, REF, REF, REF, REF) -> REF;
    Ask "ask" (REF, REF, REF) -> REF;
    AskFor "ask_for" (REF, REF, REF, I32, REF) -> REF;
    Finish "finish" (REF);
    Constant "constant" (I32) -> REF;
    KeepConstant "keep_constant" (I32, REF);
    Parallel "parallel" (I32, REF, REF) -> REF;

    Add "add" (REF, REF) -> REF;
    Subtract "subtract" (REF, REF) -> REF;
    Multiply "multiply" (REF, REF) -> REF;
    Divide "divide" (REF, REF) -> REF;
    Remainder "remainder" (REF, REF) -> REF;
    Negate "negate" (REF) -> REF;
    Amount "amount" (REF, REF, I32) -> REF;
    Compare "compare" (REF, REF) -> I32;
    IntDecimal "int_decimal" (I64) -> REF;
    DecimalRound "decimal_round" (REF) -> I64;

    Text "text" (I32) -> REF;
    TextLength "text_length" (REF) -> I64;
    TextContains "text_contains" (REF, REF) -> I32;
    TextStartsWith "text_starts_with" (REF, REF) -> I32;
    TextEndsWith "text_ends_with" (REF, REF) -> I32;
    TextSplit "text_split" (REF, REF) -> REF;
    TextLines "text_lines" (REF) -> REF;
    TextTrim "text_trim" (REF) -> REF;
    TextLower "text_lower" (REF) -> REF;
    TextUpper "text_upper" (REF) -> REF;
    TextReplace "text_replace" (REF, REF, REF) -> REF;
    TextInt "text_int" (REF) -> REF;
    TextDecimal "text_decimal" (REF) -> REF;

    List "list" (I32) -> REF;
    ListMore "list_more" (REF, I32) -> REF;
    Spread "spread" (REF);
    Range "range" (I64, I64) -> REF;
    ListLength "list_length" (REF) -> I64;
    ListItem "list_item" (REF, I64) -> REF;
    ListItemInt "list_item_int" (REF, I64) -> I64;
    ListItemWord "list_item_word" (REF, I64) -> I32;
    ListGet "list_get" (REF, I64) -> REF;
    ListFirst "list_first" (REF) -> REF;
    ListLast "list_last" (REF) -> REF;
    ListContains "list_contains" (REF, REF) -> I32;
    ListConcat "list_concat" (REF, REF) -> REF;
    ListReverse "list_reverse" (REF) -> REF;
    ListJoin "list_join" (REF, REF) -> REF;

    Map "map" (I32) -> REF;
    MapLength "map_length" (REF) -> I64;
    MapGet "map_get" (REF, REF) -> REF;
    MapHas "map_has" (REF, REF) -> I32;
    MapSet "map_set" (REF, REF, REF) -> REF;
    MapRemove "map_remove" (REF, REF) -> REF;
    MapKeys "map_keys" (REF) -> REF;
    MapValues "map_values" (REF) -> REF;
}

impl Operation {
    /// What a value does when somebody calls a function on it, by the names of both.
    pub fn of_value(of: &str, name: &str) -> Option<Self> {
        let wanted = format!("{of}_{name}");

        Self::ALL.iter().copied().find(|operation| operation.name() == wanted)
    }

    /// The one that gives the same as a plain number, when that is how it is held.
    pub fn giving(self, of: Option<ValType>) -> Self {
        match (self, of) {
            (Self::Inside, Some(I64)) => Self::InsideInt,
            (Self::Inside, Some(I32)) => Self::InsideWord,
            (Self::Field, Some(I64)) => Self::FieldInt,
            (Self::Field, Some(I32)) => Self::FieldWord,
            (Self::ListItem, Some(I64)) => Self::ListItemInt,
            (Self::ListItem, Some(I32)) => Self::ListItemWord,
            (same, _) => same,
        }
    }
}

#[cfg(test)]
mod tests {
    use keela_host::{Image, Options, config, run_module};
    use wasm_encoder::{
        CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection,
        ImportSection, Module, TypeSection,
    };

    use super::*;

    #[test]
    fn the_runtime_offers_every_operation_with_the_same_types() {
        let mut types = TypeSection::new();
        let mut imports = ImportSection::new();

        for (index, operation) in (0..).zip(Operation::ALL) {
            let (takes, gives) = operation.signature();

            types.ty().function(takes.iter().copied(), gives.iter().copied());
            imports.import("keela", operation.name(), EntityType::Function(index));
        }

        let count = Operation::ALL.len() as u32;
        let mut functions = FunctionSection::new();
        let mut exports = ExportSection::new();
        let mut code = CodeSection::new();
        let mut empty = Function::new([]);

        types.ty().function([], []);
        functions.function(count);
        exports.export("start", ExportKind::Func, count);
        exports.export("main", ExportKind::Func, count);
        empty.instructions().end();
        code.function(&empty);

        let mut module = Module::new();

        module
            .section(&types)
            .section(&imports)
            .section(&functions)
            .section(&exports)
            .section(&code);

        let engine = wasmtime::Engine::new(&config()).unwrap();
        let module = wasmtime::Module::new(&engine, module.finish()).unwrap();

        // The program does nothing, and starts only when all that it asks for is there.
        if let Err(error) = run_module(&module, Image::default(), Options::default()) {
            panic!("{error}");
        }
    }
}
