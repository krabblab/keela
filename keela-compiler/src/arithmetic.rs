//! Calculations with Ints that stop when the result has no place in 64 bits.

use wasm_encoder::{Instruction, ValType};

use crate::function::Function;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Arithmetic {
    Add,
    Subtract,
    Multiply,
}

/// Compiles one. It takes two Ints and gives one. What stops in it has no place of its own, so the
/// error shows who called it.
pub(crate) fn compile(operation: Arithmetic) -> Function {
    let mut function = Function::new(2);

    match operation {
        Arithmetic::Add => sum(&mut function, &Instruction::I64Add),
        Arithmetic::Subtract => sum(&mut function, &Instruction::I64Sub),
        Arithmetic::Multiply => product(&mut function),
    }

    function.end();

    function
}

fn sum(function: &mut Function, calculate: &Instruction<'_>) {
    use Instruction as I;

    let result = function.local(ValType::I64);

    function.get(0);
    function.get(1);
    function.emit(calculate);
    function.set(result);

    // The sign of the result is wrong when it differs from that of the first number, although the
    // second one could not have changed it.
    function.get(0);
    function.get(result);
    function.emit(&I::I64Xor);

    if matches!(calculate, I::I64Add) {
        function.get(1);
        function.get(result);
    } else {
        function.get(0);
        function.get(1);
    }

    function.emit(&I::I64Xor);
    function.emit(&I::I64And);
    function.emit(&I::I64Const(0));
    function.emit(&I::I64LtS);
    function.when(None);
    overflow(function);
    function.close();
    function.get(result);
}

fn product(function: &mut Function) {
    use Instruction as I;

    let result = function.local(ValType::I64);

    function.get(0);
    function.get(1);
    function.emit(&I::I64Mul);
    function.set(result);

    // Two numbers of 32 bits always fit, and looking at them is faster than dividing.
    for number in [0, 1] {
        function.get(number);
        function.emit(&I::I64Extend32S);
        function.get(number);
        function.emit(&I::I64Eq);
    }

    function.emit(&I::I32And);
    function.when(None);
    function.get(result);
    function.emit(&I::Return);
    function.close();

    function.get(0);
    function.emit(&I::I64Eqz);
    function.when(None);
    function.emit(&I::I64Const(0));
    function.emit(&I::Return);
    function.close();

    // Dividing the smallest number by -1 stops here on its own, and that product is too large too.
    function.get(result);
    function.get(0);
    function.emit(&I::I64DivS);
    function.get(1);
    function.emit(&I::I64Ne);
    function.when(None);
    overflow(function);
    function.close();
    function.get(result);
}

/// Stops with the one trap that means a number is too large.
fn overflow(function: &mut Function) {
    function.emit(&Instruction::I64Const(i64::MIN));
    function.emit(&Instruction::I64Const(-1));
    function.emit(&Instruction::I64DivS);
    function.emit(&Instruction::Drop);
}
