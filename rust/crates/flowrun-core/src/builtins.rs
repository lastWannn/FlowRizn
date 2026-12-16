//! FlowRun's predefined functions: original Scala 20 + extended C++-style
//! standard library (`<ctime>`, `<cmath>`, `<algorithm>`, `<numeric>`,
//! `<cstdlib>`, `<string>`, `<iomanip>`, and type conversions).

/// A function FlowRun provides without the user declaring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    // --- Original FlowRun 20 ---
    // numbers (<cmath>, <cstdlib>)
    Abs,
    Floor,
    Ceil,
    Sqrt,
    Pow,
    RandomInteger,
    Sin,
    Cos,
    Tan,
    Ln,
    Log10,
    Log2,
    // strings, arrays
    Length,
    CharAt,
    // matrices
    NumRows,
    NumCols,
    // conversions
    RealToInteger,
    StringToInteger,
    // misc
    ReadInput,
    ClearOutput,

    // --- Extended C++-first Standard Library ---
    // <ctime> — waktu & pengukuran eksekusi
    Clock,
    ClocksPerSec,
    Time,
    DiffTime,
    NowMs,
    NowUs,
    ElapsedMs,
    ElapsedSec,
    // <cmath> — matematika lanjutan
    Round,
    Trunc,
    Cbrt,
    Exp,
    Hypot,
    Asin,
    Acos,
    Atan,
    Atan2,
    Fmod,
    // <algorithm> & <numeric>
    Min,
    Max,
    Clamp,
    Gcd,
    Lcm,
    // <cstdlib> — bilangan acak lanjutan
    RandomRange,
    RandomReal,
    // <string> — manipulasi teks
    Substring,
    IndexOf,
    Contains,
    ToUpper,
    ToLower,
    Trim,
    Replace,
    // Konversi tipe & <iomanip>
    IntToReal,
    IntToString,
    RealToString,
    StringToReal,
    BoolToString,
    Fixed,
}

/// Metadata for the editor's function library reference panel.
#[derive(Debug, Clone, Copy)]
pub struct BuiltinInfo {
    pub builtin: Builtin,
    pub name: &'static str,
    pub header: &'static str,
    pub category: &'static str,
    pub signature: &'static str,
    pub returns: &'static str,
    pub summary: &'static str,
    pub example: &'static str,
}

/// Every builtin with the spelling the editor writes into expressions.
pub const ALL: &[(&str, Builtin)] = &[
    // Original 20
    ("abs", Builtin::Abs),
    ("floor", Builtin::Floor),
    ("ceil", Builtin::Ceil),
    ("sqrt", Builtin::Sqrt),
    ("pow", Builtin::Pow),
    ("randomInt", Builtin::RandomInteger),
    ("sin", Builtin::Sin),
    ("cos", Builtin::Cos),
    ("tan", Builtin::Tan),
    ("ln", Builtin::Ln),
    ("log", Builtin::Log10),
    ("log2", Builtin::Log2),
    ("length", Builtin::Length),
    ("charAt", Builtin::CharAt),
    ("numRows", Builtin::NumRows),
    ("numCols", Builtin::NumCols),
    ("real2int", Builtin::RealToInteger),
    ("string2int", Builtin::StringToInteger),
    ("readInput", Builtin::ReadInput),
    ("clearOutput", Builtin::ClearOutput),
    // <ctime>
    ("clock", Builtin::Clock),
    ("clocksPerSec", Builtin::ClocksPerSec),
    ("time", Builtin::Time),
    ("difftime", Builtin::DiffTime),
    ("nowMs", Builtin::NowMs),
    ("nowUs", Builtin::NowUs),
    ("elapsedMs", Builtin::ElapsedMs),
    ("elapsedSec", Builtin::ElapsedSec),
    // <cmath>
    ("round", Builtin::Round),
    ("trunc", Builtin::Trunc),
    ("cbrt", Builtin::Cbrt),
    ("exp", Builtin::Exp),
    ("hypot", Builtin::Hypot),
    ("asin", Builtin::Asin),
    ("acos", Builtin::Acos),
    ("atan", Builtin::Atan),
    ("atan2", Builtin::Atan2),
    ("fmod", Builtin::Fmod),
    // <algorithm> & <numeric>
    ("min", Builtin::Min),
    ("max", Builtin::Max),
    ("clamp", Builtin::Clamp),
    ("gcd", Builtin::Gcd),
    ("lcm", Builtin::Lcm),
    // <cstdlib>
    ("randomRange", Builtin::RandomRange),
    ("randomReal", Builtin::RandomReal),
    // <string>
    ("substring", Builtin::Substring),
    ("indexOf", Builtin::IndexOf),
    ("contains", Builtin::Contains),
    ("toUpper", Builtin::ToUpper),
    ("toLower", Builtin::ToLower),
    ("trim", Builtin::Trim),
    ("replace", Builtin::Replace),
    // Konversi & <iomanip>
    ("int2real", Builtin::IntToReal),
    ("int2string", Builtin::IntToString),
    ("real2string", Builtin::RealToString),
    ("string2real", Builtin::StringToReal),
    ("bool2string", Builtin::BoolToString),
    ("fixed", Builtin::Fixed),
];

/// Full catalog exposed to the browser editor's Pustaka Fungsi panel.
pub const CATALOG: &[BuiltinInfo] = &[
    // --- <ctime> ---
    BuiltinInfo {
        builtin: Builtin::Clock,
        name: "clock",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "clock()",
        returns: "Real",
        summary: "Mengembalikan jumlah clock tick CPU saat ini (1.000.000 tick/detik).",
        example: "t1 = clock()",
    },
    BuiltinInfo {
        builtin: Builtin::ClocksPerSec,
        name: "clocksPerSec",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "clocksPerSec()",
        returns: "Real",
        summary: "Konstanta CLOCKS_PER_SEC (1.000.000) untuk mengubah tick clock() ke detik.",
        example: "(t2 - t1) / clocksPerSec()",
    },
    BuiltinInfo {
        builtin: Builtin::Time,
        name: "time",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "time()",
        returns: "Real",
        summary: "Timestamp Unix saat ini dalam detik sejak 1 Jan 1970 (setara time(nullptr)).",
        example: "ts = time()",
    },
    BuiltinInfo {
        builtin: Builtin::DiffTime,
        name: "difftime",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "difftime(t2, t1)",
        returns: "Real",
        summary: "Selisih waktu t2 - t1 dalam detik (setara std::difftime).",
        example: "difftime(akhir, mulai)",
    },
    BuiltinInfo {
        builtin: Builtin::NowMs,
        name: "nowMs",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "nowMs()",
        returns: "Real",
        summary: "Waktu monotonic resolusi tinggi saat ini dalam milidetik (ms).",
        example: "mulai = nowMs()",
    },
    BuiltinInfo {
        builtin: Builtin::NowUs,
        name: "nowUs",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "nowUs()",
        returns: "Real",
        summary: "Waktu monotonic resolusi tinggi saat ini dalam mikrodetik (µs).",
        example: "mulai = nowUs()",
    },
    BuiltinInfo {
        builtin: Builtin::ElapsedMs,
        name: "elapsedMs",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "elapsedMs(startMs)",
        returns: "Real",
        summary: "Durasi berjalan sejak startMs (dari nowMs()) dalam milidetik.",
        example: "durasi = elapsedMs(mulai)",
    },
    BuiltinInfo {
        builtin: Builtin::ElapsedSec,
        name: "elapsedSec",
        header: "<ctime>",
        category: "Waktu & Benchmark",
        signature: "elapsedSec(startClock)",
        returns: "Real",
        summary: "Durasi berjalan sejak startClock (dari clock()) dalam detik.",
        example: "detik = elapsedSec(t1)",
    },
    // --- <algorithm> & <numeric> ---
    BuiltinInfo {
        builtin: Builtin::Min,
        name: "min",
        header: "<algorithm>",
        category: "Algoritma & Utilitas",
        signature: "min(a, b)",
        returns: "Integer/Real",
        summary: "Mengembalikan nilai terkecil antara a dan b.",
        example: "min(10, 25)",
    },
    BuiltinInfo {
        builtin: Builtin::Max,
        name: "max",
        header: "<algorithm>",
        category: "Algoritma & Utilitas",
        signature: "max(a, b)",
        returns: "Integer/Real",
        summary: "Mengembalikan nilai terbesar antara a dan b.",
        example: "max(10, 25)",
    },
    BuiltinInfo {
        builtin: Builtin::Clamp,
        name: "clamp",
        header: "<algorithm>",
        category: "Algoritma & Utilitas",
        signature: "clamp(x, lo, hi)",
        returns: "Integer/Real",
        summary: "Membatasi nilai x agar berada di rentang [lo, hi].",
        example: "clamp(nilai, 0, 100)",
    },
    BuiltinInfo {
        builtin: Builtin::Gcd,
        name: "gcd",
        header: "<numeric>",
        category: "Algoritma & Utilitas",
        signature: "gcd(a, b)",
        returns: "Integer",
        summary: "Faktor Persekutuan Terbesar (FPB / Greatest Common Divisor).",
        example: "gcd(48, 18)",
    },
    BuiltinInfo {
        builtin: Builtin::Lcm,
        name: "lcm",
        header: "<numeric>",
        category: "Algoritma & Utilitas",
        signature: "lcm(a, b)",
        returns: "Integer",
        summary: "Kelipatan Persekutuan Terkecil (KPK / Least Common Multiple).",
        example: "lcm(12, 18)",
    },
    // --- <cmath> ---
    BuiltinInfo {
        builtin: Builtin::Abs,
        name: "abs",
        header: "<cmath>",
        category: "Matematika",
        signature: "abs(x)",
        returns: "Integer/Real",
        summary: "Nilai mutlak (absolut) dari x.",
        example: "abs(-42)",
    },
    BuiltinInfo {
        builtin: Builtin::Sqrt,
        name: "sqrt",
        header: "<cmath>",
        category: "Matematika",
        signature: "sqrt(x)",
        returns: "Real",
        summary: "Akar kuadrat dari x.",
        example: "sqrt(16)",
    },
    BuiltinInfo {
        builtin: Builtin::Cbrt,
        name: "cbrt",
        header: "<cmath>",
        category: "Matematika",
        signature: "cbrt(x)",
        returns: "Real",
        summary: "Akar pangkat tiga dari x.",
        example: "cbrt(27)",
    },
    BuiltinInfo {
        builtin: Builtin::Pow,
        name: "pow",
        header: "<cmath>",
        category: "Matematika",
        signature: "pow(base, exp)",
        returns: "Integer/Real",
        summary: "Pemangkatan base^exp.",
        example: "pow(2, 10)",
    },
    BuiltinInfo {
        builtin: Builtin::Floor,
        name: "floor",
        header: "<cmath>",
        category: "Matematika",
        signature: "floor(x)",
        returns: "Real",
        summary: "Pembulatan ke bawah.",
        example: "floor(2.9)",
    },
    BuiltinInfo {
        builtin: Builtin::Ceil,
        name: "ceil",
        header: "<cmath>",
        category: "Matematika",
        signature: "ceil(x)",
        returns: "Real",
        summary: "Pembulatan ke atas.",
        example: "ceil(2.1)",
    },
    BuiltinInfo {
        builtin: Builtin::Round,
        name: "round",
        header: "<cmath>",
        category: "Matematika",
        signature: "round(x)",
        returns: "Real",
        summary: "Pembulatan ke bilangan bulat terdekat.",
        example: "round(2.5)",
    },
    BuiltinInfo {
        builtin: Builtin::Trunc,
        name: "trunc",
        header: "<cmath>",
        category: "Matematika",
        signature: "trunc(x)",
        returns: "Real",
        summary: "Membuang bagian desimal menuju nol.",
        example: "trunc(-2.9)",
    },
    BuiltinInfo {
        builtin: Builtin::Fmod,
        name: "fmod",
        header: "<cmath>",
        category: "Matematika",
        signature: "fmod(a, b)",
        returns: "Real",
        summary: "Sisa pembagian floating-point a mod b.",
        example: "fmod(5.5, 2.0)",
    },
    BuiltinInfo {
        builtin: Builtin::Exp,
        name: "exp",
        header: "<cmath>",
        category: "Matematika",
        signature: "exp(x)",
        returns: "Real",
        summary: "Fungsi eksponensial e^x.",
        example: "exp(1)",
    },
    BuiltinInfo {
        builtin: Builtin::Hypot,
        name: "hypot",
        header: "<cmath>",
        category: "Matematika",
        signature: "hypot(a, b)",
        returns: "Real",
        summary: "Panjang sisi miring segitiga siku-siku sqrt(a² + b²).",
        example: "hypot(3, 4)",
    },
    BuiltinInfo {
        builtin: Builtin::Ln,
        name: "ln",
        header: "<cmath>",
        category: "Matematika",
        signature: "ln(x)",
        returns: "Real",
        summary: "Logaritma natural (basis e).",
        example: "ln(2.71828)",
    },
    BuiltinInfo {
        builtin: Builtin::Log10,
        name: "log",
        header: "<cmath>",
        category: "Matematika",
        signature: "log(x)",
        returns: "Real",
        summary: "Logaritma basis 10.",
        example: "log(1000)",
    },
    BuiltinInfo {
        builtin: Builtin::Log2,
        name: "log2",
        header: "<cmath>",
        category: "Matematika",
        signature: "log2(x)",
        returns: "Real",
        summary: "Logaritma basis 2 (berguna untuk analisis O(n log n)).",
        example: "log2(1024)",
    },
    BuiltinInfo {
        builtin: Builtin::Sin,
        name: "sin",
        header: "<cmath>",
        category: "Matematika",
        signature: "sin(x)",
        returns: "Real",
        summary: "Sinus sudut x dalam radian.",
        example: "sin(0)",
    },
    BuiltinInfo {
        builtin: Builtin::Cos,
        name: "cos",
        header: "<cmath>",
        category: "Matematika",
        signature: "cos(x)",
        returns: "Real",
        summary: "Kosinus sudut x dalam radian.",
        example: "cos(0)",
    },
    BuiltinInfo {
        builtin: Builtin::Tan,
        name: "tan",
        header: "<cmath>",
        category: "Matematika",
        signature: "tan(x)",
        returns: "Real",
        summary: "Tangen sudut x dalam radian.",
        example: "tan(0)",
    },
    BuiltinInfo {
        builtin: Builtin::Asin,
        name: "asin",
        header: "<cmath>",
        category: "Matematika",
        signature: "asin(x)",
        returns: "Real",
        summary: "Arcsinus x dalam radian.",
        example: "asin(1)",
    },
    BuiltinInfo {
        builtin: Builtin::Acos,
        name: "acos",
        header: "<cmath>",
        category: "Matematika",
        signature: "acos(x)",
        returns: "Real",
        summary: "Arckosinus x dalam radian.",
        example: "acos(1)",
    },
    BuiltinInfo {
        builtin: Builtin::Atan,
        name: "atan",
        header: "<cmath>",
        category: "Matematika",
        signature: "atan(x)",
        returns: "Real",
        summary: "Arctangen x dalam radian.",
        example: "atan(1)",
    },
    BuiltinInfo {
        builtin: Builtin::Atan2,
        name: "atan2",
        header: "<cmath>",
        category: "Matematika",
        signature: "atan2(y, x)",
        returns: "Real",
        summary: "Sudut kuadran penuh dari koordinat (x, y) dalam radian.",
        example: "atan2(1, 1)",
    },
    // --- <cstdlib> ---
    BuiltinInfo {
        builtin: Builtin::RandomInteger,
        name: "randomInt",
        header: "<cstdlib>",
        category: "Acak (Random)",
        signature: "randomInt(n)",
        returns: "Integer",
        summary: "Bilangan bulat acak dalam rentang [0, n - 1].",
        example: "randomInt(100)",
    },
    BuiltinInfo {
        builtin: Builtin::RandomRange,
        name: "randomRange",
        header: "<cstdlib>",
        category: "Acak (Random)",
        signature: "randomRange(lo, hi)",
        returns: "Integer",
        summary: "Bilangan bulat acak inklusif dalam rentang [lo, hi].",
        example: "randomRange(1, 100)",
    },
    BuiltinInfo {
        builtin: Builtin::RandomReal,
        name: "randomReal",
        header: "<cstdlib>",
        category: "Acak (Random)",
        signature: "randomReal()",
        returns: "Real",
        summary: "Bilangan desimal acak dalam rentang [0.0, 1.0).",
        example: "randomReal()",
    },
    // --- <string> & Array/Matriks ---
    BuiltinInfo {
        builtin: Builtin::Length,
        name: "length",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "length(x)",
        returns: "Integer",
        summary: "Panjang string atau jumlah elemen array.",
        example: "length(data)",
    },
    BuiltinInfo {
        builtin: Builtin::CharAt,
        name: "charAt",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "charAt(s, i)",
        returns: "String",
        summary: "Mengambil 1 karakter pada indeks i dari string s.",
        example: "charAt(\"Halo\", 0)",
    },
    BuiltinInfo {
        builtin: Builtin::Substring,
        name: "substring",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "substring(s, start, end)",
        returns: "String",
        summary: "Memotong bagian string dari indeks start hingga sebelum end.",
        example: "substring(\"FlowRun\", 0, 4)",
    },
    BuiltinInfo {
        builtin: Builtin::IndexOf,
        name: "indexOf",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "indexOf(s, sub)",
        returns: "Integer",
        summary: "Indeks kemunculan pertama sub di dalam s (-1 jika tidak ditemukan).",
        example: "indexOf(\"algoritma\", \"rit\")",
    },
    BuiltinInfo {
        builtin: Builtin::Contains,
        name: "contains",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "contains(s, sub)",
        returns: "Boolean",
        summary: "Bernilai true jika string s memuat substring sub.",
        example: "contains(\"Merge Sort\", \"Sort\")",
    },
    BuiltinInfo {
        builtin: Builtin::ToUpper,
        name: "toUpper",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "toUpper(s)",
        returns: "String",
        summary: "Mengubah seluruh huruf dalam string menjadi HURUF BESAR.",
        example: "toUpper(\"flowrun\")",
    },
    BuiltinInfo {
        builtin: Builtin::ToLower,
        name: "toLower",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "toLower(s)",
        returns: "String",
        summary: "Mengubah seluruh huruf dalam string menjadi huruf kecil.",
        example: "toLower(\"FLOWRUN\")",
    },
    BuiltinInfo {
        builtin: Builtin::Trim,
        name: "trim",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "trim(s)",
        returns: "String",
        summary: "Menghapus spasi/whitespace di awal dan akhir string.",
        example: "trim(\"  halo  \")",
    },
    BuiltinInfo {
        builtin: Builtin::Replace,
        name: "replace",
        header: "<string>",
        category: "Teks, Array & Matriks",
        signature: "replace(s, from, to)",
        returns: "String",
        summary: "Mengganti semua kemunculan teks from dengan to di dalam s.",
        example: "replace(\"a-b-c\", \"-\", \", \")",
    },
    BuiltinInfo {
        builtin: Builtin::NumRows,
        name: "numRows",
        header: "Matriks",
        category: "Teks, Array & Matriks",
        signature: "numRows(m)",
        returns: "Integer",
        summary: "Jumlah baris pada matriks m.",
        example: "numRows(matriks)",
    },
    BuiltinInfo {
        builtin: Builtin::NumCols,
        name: "numCols",
        header: "Matriks",
        category: "Teks, Array & Matriks",
        signature: "numCols(m)",
        returns: "Integer",
        summary: "Jumlah kolom pada matriks m.",
        example: "numCols(matriks)",
    },
    // --- Konversi & Format (<iomanip>) ---
    BuiltinInfo {
        builtin: Builtin::Fixed,
        name: "fixed",
        header: "<iomanip>",
        category: "Konversi & Format",
        signature: "fixed(x, digits)",
        returns: "String",
        summary: "Format angka x menjadi string dengan tepat digits angka di belakang koma.",
        example: "fixed(durasi, 6)",
    },
    BuiltinInfo {
        builtin: Builtin::RealToInteger,
        name: "real2int",
        header: "Konversi",
        category: "Konversi & Format",
        signature: "real2int(x)",
        returns: "Integer",
        summary: "Mengonversi Real menjadi Integer (membuang desimal).",
        example: "real2int(3.9)",
    },
    BuiltinInfo {
        builtin: Builtin::IntToReal,
        name: "int2real",
        header: "Konversi",
        category: "Konversi & Format",
        signature: "int2real(n)",
        returns: "Real",
        summary: "Mengonversi Integer menjadi Real.",
        example: "int2real(5) / 2",
    },
    BuiltinInfo {
        builtin: Builtin::StringToInteger,
        name: "string2int",
        header: "Konversi",
        category: "Konversi & Format",
        signature: "string2int(s)",
        returns: "Integer",
        summary: "Mengonversi string angka menjadi Integer.",
        example: "string2int(\"123\")",
    },
    BuiltinInfo {
        builtin: Builtin::StringToReal,
        name: "string2real",
        header: "Konversi",
        category: "Konversi & Format",
        signature: "string2real(s)",
        returns: "Real",
        summary: "Mengonversi string desimal menjadi Real.",
        example: "string2real(\"3.14\")",
    },
    BuiltinInfo {
        builtin: Builtin::IntToString,
        name: "int2string",
        header: "Konversi",
        category: "Konversi & Format",
        signature: "int2string(n)",
        returns: "String",
        summary: "Mengonversi Integer menjadi String.",
        example: "int2string(42)",
    },
    BuiltinInfo {
        builtin: Builtin::RealToString,
        name: "real2string",
        header: "Konversi",
        category: "Konversi & Format",
        signature: "real2string(x)",
        returns: "String",
        summary: "Mengonversi Real menjadi String.",
        example: "real2string(3.14)",
    },
    BuiltinInfo {
        builtin: Builtin::BoolToString,
        name: "bool2string",
        header: "Konversi",
        category: "Konversi & Format",
        signature: "bool2string(b)",
        returns: "String",
        summary: "Mengonversi Boolean menjadi String (\"true\" / \"false\").",
        example: "bool2string(x > 0)",
    },
    // --- I/O ---
    BuiltinInfo {
        builtin: Builtin::ReadInput,
        name: "readInput",
        header: "<iostream>",
        category: "Input / Output",
        signature: "readInput([prompt])",
        returns: "Nilai",
        summary: "Membaca input pengguna secara langsung di dalam ekspresi.",
        example: "n = readInput(\"Masukkan n\")",
    },
    BuiltinInfo {
        builtin: Builtin::ClearOutput,
        name: "clearOutput",
        header: "<iostream>",
        category: "Input / Output",
        signature: "clearOutput()",
        returns: "Void",
        summary: "Membersihkan seluruh teks di panel Output.",
        example: "clearOutput()",
    },
];

/// Resolve a name to a builtin, like `PredefinedFunction.withName`.
pub fn lookup(name: &str) -> Option<Builtin> {
    ALL.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// Number of arguments the function expects.
///
/// `readInput` may be called with an optional prompt and `clearOutput` takes
/// none, so those two are validated by the interpreter instead.
pub fn arity(builtin: Builtin) -> Option<usize> {
    Some(match builtin {
        Builtin::Clock
        | Builtin::ClocksPerSec
        | Builtin::Time
        | Builtin::NowMs
        | Builtin::NowUs
        | Builtin::RandomReal => 0,
        Builtin::Pow
        | Builtin::CharAt
        | Builtin::DiffTime
        | Builtin::Hypot
        | Builtin::Atan2
        | Builtin::Fmod
        | Builtin::Min
        | Builtin::Max
        | Builtin::Gcd
        | Builtin::Lcm
        | Builtin::RandomRange
        | Builtin::IndexOf
        | Builtin::Contains
        | Builtin::Fixed => 2,
        Builtin::Clamp | Builtin::Substring | Builtin::Replace => 3,
        Builtin::ReadInput | Builtin::ClearOutput => return None,
        _ => 1,
    })
}

/// Is this a function that produces program output rather than a value?
pub fn needs_host(builtin: Builtin) -> bool {
    matches!(builtin, Builtin::ReadInput | Builtin::ClearOutput)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_name_is_unique_and_resolvable() {
        let mut seen = HashSet::new();
        for (name, builtin) in ALL {
            assert!(seen.insert(*name), "duplicate builtin name {name}");
            assert_eq!(lookup(name), Some(*builtin));
        }
        assert_eq!(CATALOG.len(), ALL.len(), "every builtin must be in CATALOG");
    }

    #[test]
    fn matches_the_scala_function_list() {
        // Every original Scala builtin remains present, plus the extended C++ stdlib.
        assert!(ALL.len() >= 20);
        for name in [
            "abs",
            "floor",
            "ceil",
            "sqrt",
            "pow",
            "randomInt",
            "sin",
            "cos",
            "tan",
            "ln",
            "log",
            "log2",
            "length",
            "charAt",
            "numRows",
            "numCols",
            "real2int",
            "string2int",
            "readInput",
            "clearOutput",
            // Key C++ <ctime> & stdlib additions
            "clock",
            "clocksPerSec",
            "time",
            "difftime",
            "nowMs",
            "nowUs",
            "elapsedMs",
            "elapsedSec",
            "min",
            "max",
            "clamp",
            "gcd",
            "lcm",
            "fixed",
            "substring",
        ] {
            assert!(lookup(name).is_some(), "missing builtin {name}");
        }
    }

    #[test]
    fn arity_matches_the_original_checks() {
        assert_eq!(arity(Builtin::Pow), Some(2));
        assert_eq!(arity(Builtin::CharAt), Some(2));
        assert_eq!(arity(Builtin::Length), Some(1));
        assert_eq!(arity(Builtin::Clock), Some(0));
        assert_eq!(arity(Builtin::DiffTime), Some(2));
        assert_eq!(arity(Builtin::Clamp), Some(3));
        // Host functions validate their own arguments.
        assert_eq!(arity(Builtin::ReadInput), None);
        assert_eq!(arity(Builtin::ClearOutput), None);
    }

    #[test]
    fn unknown_names_do_not_resolve() {
        assert_eq!(lookup("print"), None);
        assert_eq!(lookup("Abs"), None, "names are case sensitive");
    }
}
