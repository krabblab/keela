//! Exact calculation with Decimals.
//!
//! A Decimal has at most 28 digits, and as many of them can stand behind the dot. The library that
//! holds them rounds without a word whenever a result does not fit, so the results are worked out
//! here, as whole numbers and a count of the digits behind the dot. Only a division rounds.

use rust_decimal::Decimal;

/// Gives nothing when the result has more digits than there are.
pub(crate) type Calculation = fn(Decimal, Decimal) -> Option<Decimal>;

/// The most digits, and the most of them behind the dot.
const MOST: i32 = 28;

/// The first whole number with too many digits.
const END: i128 = 10_i128.pow(MOST as u32);

pub(crate) fn parse(text: &str) -> Option<Decimal> {
    // The library counts zeros at the end as digits, and Keela itself writes `1.0`.
    let short = match text.split_once('.') {
        Some(_) => text.trim_end_matches('0').trim_end_matches('.'),
        None => text,
    };

    let value = Decimal::from_str_exact(short).ok()?;

    exact(value.mantissa(), scale(value))
}

pub(crate) fn add(a: Decimal, b: Decimal) -> Option<Decimal> {
    let (a, b) = (a.normalize(), b.normalize());
    let common = scale(a).max(scale(b));

    // One that is too long to be lined up is so much larger that the sum has too many digits too.
    let lined_up = |value: Decimal| value.mantissa().checked_mul(ten_to(common - scale(value))?);

    exact(lined_up(a)?.checked_add(lined_up(b)?)?, common)
}

pub(crate) fn multiply(a: Decimal, b: Decimal) -> Option<Decimal> {
    let (mut x, mut y) = (a.mantissa(), b.mantissa());
    let mut scale = scale(a) + scale(b);

    for number in [&mut x, &mut y] {
        while scale > 0 && *number % 10 == 0 {
            *number /= 10;
            scale -= 1;
        }
    }

    // A two in one and a five in the other are a zero at the end too.
    while scale > 0 {
        if x % 2 == 0 && y % 5 == 0 {
            (x, y) = (x / 2, y / 5);
        } else if x % 5 == 0 && y % 2 == 0 {
            (x, y) = (x / 5, y / 2);
        } else {
            break;
        }

        scale -= 1;
    }

    exact(x.checked_mul(y)?, scale)
}

/// Divides by something that is not zero. A result that needs more digits is rounded in the last one,
/// unless nothing would be left of it.
pub(crate) fn divide(a: Decimal, b: Decimal) -> Option<Decimal> {
    let (over, under) = (a.mantissa().abs(), b.mantissa().abs());
    let sign = a.mantissa().signum() * b.mantissa().signum();
    let mut scale = scale(a) - scale(b);
    let (mut whole, mut rest) = (over / under, over % under);

    // As on paper: each step brings one more digit down.
    while scale < 0 || rest > 0 && scale < MOST && whole < END / 10 {
        rest *= 10;
        whole = whole.checked_mul(10)? + rest / under;
        rest %= under;
        scale += 1;
    }

    if 2 * rest >= under {
        whole += 1;
    }

    if whole == 0 && rest > 0 {
        return None;
    }

    exact(sign * whole, scale)
}

/// Multiplies, and keeps so many digits behind the dot. Gives nothing only when the result is too
/// large.
pub(crate) fn multiply_to(a: Decimal, b: Decimal, digits: u32) -> Option<Decimal> {
    // The library rounds to its own number of digits first, which is far more than are kept.
    let product = multiply(a, b).or_else(|| a.checked_mul(b))?;

    rounded(product, digits)
}

/// Divides by something that is not zero, and keeps so many digits behind the dot.
pub(crate) fn divide_to(a: Decimal, b: Decimal, digits: u32) -> Option<Decimal> {
    let result = divide(a, b).or_else(|| a.checked_div(b))?;

    rounded(result, digits)
}

fn rounded(value: Decimal, digits: u32) -> Option<Decimal> {
    let strategy = rust_decimal::RoundingStrategy::MidpointAwayFromZero;
    let short = value.round_dp_with_strategy(digits, strategy);

    exact(short.mantissa(), scale(short))
}

/// What is left of a division by something that is not zero, with the sign of the first number.
pub(crate) fn remainder(a: Decimal, b: Decimal) -> Option<Decimal> {
    let common = scale(a).max(scale(b));

    // One that is too long to be lined up is larger than the first number, which then is the rest.
    let Some(under) = ten_to(common - scale(b)).and_then(|ten| b.mantissa().checked_mul(ten))
    else {
        return Some(a);
    };

    let mut rest = a.mantissa() % under;

    // The digits come down one by one, because all of them together may not fit.
    for _ in scale(a)..common {
        rest = rest * 10 % under;
    }

    exact(rest, common)
}

/// A Decimal of these digits, without zeros at its end.
fn exact(mut digits: i128, mut scale: i32) -> Option<Decimal> {
    while scale > 0 && digits % 10 == 0 {
        digits /= 10;
        scale -= 1;
    }

    if digits.abs() >= END || scale > MOST {
        return None;
    }

    Decimal::try_from_i128_with_scale(digits, scale.try_into().ok()?).ok()
}

fn ten_to(power: i32) -> Option<i128> {
    10_i128.checked_pow(power.try_into().ok()?)
}

/// How many digits are behind the dot.
fn scale(value: Decimal) -> i32 {
    value.scale().cast_signed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(result: Option<Decimal>) -> String {
        result.map_or("too many digits".to_owned(), |value| value.to_string())
    }

    fn number(text: &str) -> Decimal {
        parse(text).unwrap()
    }

    #[test]
    fn a_result_is_exact_or_there_is_none() {
        let none = "too many digits";

        let cases: [(Calculation, &str, &str, &str); 24] = [
            (add, "0.1", "0.2", "0.3"),
            (add, "0.5", "-0.5", "0"),
            (add, "8.87749642626621", "51429193507954312.3791", none),
            (add, "9999999999999999999999999999", "1", none),
            (add, "9999999999999999999999999999", "-0.1", none),
            (add, "5000000000000000000000000000", "-4999999999999999999999999999", "1"),
            (multiply, "0.000000000000001", "0.000000000000001", none),
            (multiply, "0.00000000000002", "0.00000000000005", "0.000000000000000000000000001"),
            (multiply, "0.2", "0.5", "0.1"),
            (multiply, "0.0000000000000000000000000001", "10000", "0.000000000000000000000001"),
            (multiply, "123456789012345678901234567", "100", none),
            (multiply, "-1.5", "0", "0"),
            (multiply, "100000000000000000000", "1.2345678901234567893", "123456789012345678930"),
            (multiply, "1.2345678901234567893", "20000000000", "24691357802.469135786"),
            (divide, "1", "8", "0.125"),
            (divide, "1", "3", "0.3333333333333333333333333333"),
            (divide, "200", "-3", "-66.66666666666666666666666667"),
            (divide, "0.0000000000000000000000000001", "1000", none),
            (divide, "9999999999999999999999999999", "0.1", none),
            (remainder, "-7.5", "2", "-1.5"),
            (remainder, "7.5", "-2", "1.5"),
            (remainder, "99999999999999999994", "372.52902984619140625", "366.52902984619140625"),
            (remainder, "9999999999999999999999999999", "0.0000000000000000000000000003", "0"),
            (
                remainder,
                "0.0000000000000000000000000001",
                "9999999999999999999999999999",
                "0.0000000000000000000000000001",
            ),
        ];

        for (calculate, a, b, wanted) in cases {
            assert_eq!(shown(calculate(number(a), number(b))), wanted, "{a} and {b}");
        }

        assert_eq!(parse("79228162514264337593543950335"), None);
        assert_eq!(parse("9999999999999999999999999999.0"), parse("9999999999999999999999999999"));
        assert_eq!(shown(parse("1.50000000000000000000000000000000")), "1.5");
        assert_eq!(shown(parse("-0.0")), "0");
    }

    /// What is left and what was taken away make the first number again, whatever its size.
    #[test]
    fn a_remainder_is_what_a_division_leaves() {
        let mut state = 11_u128;

        let mut next = || {
            state = state.wrapping_mul(0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645).wrapping_add(1);

            (state >> 64).cast_signed()
        };

        for _ in 0..20_000 {
            let mut one = || {
                let length = u32::try_from(next() % 28).unwrap() + 1;
                let digits = (next() << 40 | next()) % 10_i128.pow(length);

                exact(digits, i32::try_from(next() % 10).unwrap()).unwrap()
            };

            let (a, b) = (one(), one());

            if b.is_zero() {
                continue;
            }

            let line_up = |value: Decimal| value.mantissa().checked_mul(ten_to(9 - scale(value))?);

            // Those that do not fit are what the calculation has to do digit by digit.
            let (Some(x), Some(y)) = (line_up(a), line_up(b)) else {
                let rest = remainder(a, b).unwrap();

                assert!(rest < b, "{a} % {b} = {rest}");

                continue;
            };

            assert_eq!(remainder(a, b), exact(x % y, 9), "{a} % {b}");
        }
    }

    /// Compares with fractions of small whole numbers, which are always exact.
    #[test]
    fn many_results_agree_with_whole_numbers() {
        let mut state = 7_u64;

        let mut next = |most: u64| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);

            (state >> 20) % most
        };

        for _ in 0..20_000 {
            let mut one = || {
                let digits = i128::from(next(1_000_000_000_000)) - 500_000_000_000;

                (digits, i32::try_from(next(15)).unwrap())
            };

            let ((x, x_scale), (y, y_scale)) = (one(), one());
            let (a, b) = (exact(x, x_scale).unwrap(), exact(y, y_scale).unwrap());

            // Both have fewer than 13 digits, so nothing here comes near the end of an i128.
            let common = 10_i128.pow(14);
            let line_up = |digits: i128, scale: i32| digits * common / ten_to(scale).unwrap();

            let sum = line_up(x, x_scale) + line_up(y, y_scale);

            assert_eq!(add(a, b), exact(sum, 14));
            assert_eq!(multiply(a, b), exact(x * y, x_scale + y_scale));

            if let Some(product) = multiply(a, b).filter(|_| y != 0) {
                assert_eq!(divide(product, b), Some(a), "{product} / {b}");
            }
        }
    }
}
