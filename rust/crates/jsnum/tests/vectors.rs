//! Differential fuzz against V8: replays `rust/parity/jsnum/vectors.bin` (written by
//! `node rust/parity/jsnum/gen.mjs`) and compares every output bit for bit (any NaN equals any
//! NaN). Skips, loudly, when the file has not been generated. Run with `--release`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use jsnum::{conv, fmt, math};

#[derive(Clone, Debug)]
enum Val {
    D(f64),
    S(String),
}

impl Val {
    fn d(&self) -> f64 {
        match self {
            Val::D(x) => *x,
            Val::S(_) => panic!("expected a number"),
        }
    }
    fn s(&self) -> &str {
        match self {
            Val::S(s) => s,
            Val::D(_) => panic!("expected a string"),
        }
    }
    fn same(&self, other: &Val) -> bool {
        match (self, other) {
            (Val::D(a), Val::D(b)) => (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits(),
            (Val::S(a), Val::S(b)) => a == b,
            _ => false,
        }
    }
    fn show(&self) -> String {
        match self {
            Val::D(x) => format!("{x:e} (0x{:016x})", x.to_bits()),
            Val::S(s) => format!("{s:?}"),
        }
    }
}

type Imp = fn(&[Val]) -> Val;

fn implementation(name: &str) -> Option<Imp> {
    macro_rules! u {
        ($f:expr) => {
            Some(|a: &[Val]| Val::D($f(a[0].d()) as f64))
        };
    }
    macro_rules! b {
        ($f:expr) => {
            Some(|a: &[Val]| Val::D($f(a[0].d(), a[1].d()) as f64))
        };
    }
    match name {
        "sin" => u!(math::sin),
        "cos" => u!(math::cos),
        "tan" => u!(math::tan),
        "asin" => u!(math::asin),
        "acos" => u!(math::acos),
        "atan" => u!(math::atan),
        "asinh" => u!(math::asinh),
        "acosh" => u!(math::acosh),
        "atanh" => u!(math::atanh),
        "exp" => u!(math::exp),
        "expm1" => u!(math::expm1),
        "sinh" => u!(math::sinh),
        "cosh" => u!(math::cosh),
        "tanh" => u!(math::tanh),
        "log" => u!(math::log),
        "log1p" => u!(math::log1p),
        "log2" => u!(math::log2),
        "log10" => u!(math::log10),
        "cbrt" => u!(math::cbrt),
        "round" => u!(math::round),
        "floor" => u!(math::floor),
        "ceil" => u!(math::ceil),
        "trunc" => u!(math::trunc),
        "sign" => u!(math::sign),
        "abs" => u!(math::abs),
        "sqrt" => u!(math::sqrt),
        "fround" | "f32_store" => u!(math::fround),
        "clz32" => u!(math::clz32),
        "pow" | "pow_fn" => b!(math::pow),
        "atan2" => b!(math::atan2),
        "max" => b!(math::max),
        "min" => b!(math::min),
        "hypot2" | "hypot2_direct" => b!(math::hypot2),
        "hypot3" | "hypot3_direct" => {
            Some(|a: &[Val]| Val::D(math::hypot3(a[0].d(), a[1].d(), a[2].d())))
        }
        "hypot0" | "hypot1" | "hypot4" | "hypot5" => {
            Some(|a: &[Val]| Val::D(math::hypot(&a.iter().map(Val::d).collect::<Vec<_>>())))
        }
        "to_i32" | "to_i32_store" => u!(conv::to_i32),
        "to_u32" | "to_u32_store" => u!(conv::to_u32),
        "to_u8" => u!(conv::to_u8),
        "to_u8_clamped" => u!(conv::to_u8_clamped),
        "to_i8" => u!(conv::to_i8),
        "to_i16" => u!(conv::to_i16),
        "to_u16" => u!(conv::to_u16),
        "imul" => b!(conv::imul),
        "shl" => b!(conv::shl),
        "shr" => b!(conv::shr),
        "ushr" => b!(conv::ushr),
        "rem" => b!(conv::rem),
        "to_js_string" | "to_js_string_tpl" => {
            Some(|a: &[Val]| Val::S(fmt::to_js_string(a[0].d())))
        }
        "parse_float" => Some(|a: &[Val]| Val::D(fmt::parse_float(a[0].s()))),
        "parse_int" => Some(|a: &[Val]| Val::D(fmt::parse_int_radix(a[0].s(), a[1].d()))),
        _ => None,
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> &[u8] {
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        s
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn val(&mut self, t: u8) -> Val {
        match t {
            b'd' => Val::D(f64::from_le_bytes(self.take(8).try_into().unwrap())),
            b's' => {
                let n = self.u32() as usize;
                Val::S(String::from_utf8(self.take(n).to_vec()).expect("utf8 string"))
            }
            _ => panic!("unknown type tag {t}"),
        }
    }
}

#[test]
fn v8_vectors_match_bit_for_bit() {
    let path = std::env::var_os("JSNUM_VECTORS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../parity/jsnum/vectors.bin")
        });
    let Ok(buf) = std::fs::read(&path) else {
        eprintln!(
            "\n*** SKIPPED: {} not found. Generate it with `node rust/parity/jsnum/gen.mjs` (from the repo root), \
             then run `cargo test -p jsnum --release`. ***\n",
            path.display()
        );
        return;
    };
    assert_eq!(&buf[..8], b"JSNUMV1\n", "bad vectors header");
    let mut r = Reader { buf: &buf, pos: 8 };
    let mut summary: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut total_bad = 0u64;
    while r.pos < buf.len() {
        let nl = r.u8() as usize;
        let name = String::from_utf8(r.take(nl).to_vec()).unwrap();
        let ni = r.u8() as usize;
        let sig = r.take(ni).to_vec();
        let out_t = r.u8();
        let count = r.u32();
        let f =
            implementation(&name).unwrap_or_else(|| panic!("no implementation for section {name}"));
        let mut bad = 0u64;
        let mut inputs = Vec::with_capacity(ni);
        for _ in 0..count {
            inputs.clear();
            for &t in &sig {
                inputs.push(r.val(t));
            }
            let want = r.val(out_t);
            let got = f(&inputs);
            if !got.same(&want) {
                if bad < 8 {
                    let args: Vec<String> = inputs.iter().map(Val::show).collect();
                    eprintln!(
                        "{name}({}) = {} but V8 gives {}",
                        args.join(", "),
                        got.show(),
                        want.show()
                    );
                }
                bad += 1;
            }
        }
        total_bad += bad;
        summary.insert(name, (count as u64, bad));
    }
    let mut total = 0;
    for (name, (count, bad)) in &summary {
        total += count;
        eprintln!("{name:>18}: {count:>9} vectors, {bad} mismatches");
    }
    eprintln!("{total} vectors, {total_bad} mismatches");
    assert_eq!(total_bad, 0, "jsnum differs from V8");
}
