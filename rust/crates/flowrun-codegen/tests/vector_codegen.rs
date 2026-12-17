use flowrun_codegen::{generate, Language};
use flowrun_core::{
    ast::{Function, Program, Statement},
    ExpressionType, FlowRunConfig,
};

#[test]
fn generates_vector_code_for_all_13_languages() {
    let prog = Program {
        id: "pv_cg".into(),
        name: "VecDemo".into(),
        config: FlowRunConfig::default(),
        structs: vec![],
        functions: vec![],
        main: Function {
            raw_id: "main".into(),
            name: "main".into(),
            parameters: vec![],
            tpe: ExpressionType::Void,
            return_struct_name: None,
            statements: vec![
                Statement::Begin { id: "b".into() },
                Statement::Declare {
                    id: "d".into(),
                    name: "v".into(),
                    tpe: ExpressionType::IntegerArray,
                    struct_name: None,
                    init_value: None,
                    length_value: -1,
                    length_value1: "0".into(),
                    length_value2: String::new(),
                },
                Statement::Call {
                    id: "c1".into(),
                    value: "pushBack(v, 42)".into(),
                },
                Statement::Call {
                    id: "c2".into(),
                    value: "vecSort(v)".into(),
                },
                Statement::Output {
                    id: "o1".into(),
                    value: "vecSum(v)".into(),
                    newline: true,
                },
                Statement::Output {
                    id: "o2".into(),
                    value: "vecJoin(v, \", \")".into(),
                    newline: true,
                },
                Statement::Return {
                    id: "r".into(),
                    maybe_value: None,
                },
            ],
        },
        version: "0.3".into(),
        revision: 1,
    };

    for lang in [
        Language::CPlusPlus,
        Language::C,
        Language::Python,
        Language::Java,
        Language::Javascript,
        Language::NodeJs,
        Language::CSharp,
        Language::Golang,
        Language::Kotlin,
        Language::Swift,
        Language::Scala,
        Language::Ruby,
        Language::Php,
    ] {
        let res = generate(&prog, lang).unwrap_or_else(|e| panic!("{lang:?} failed: {e}"));
        assert!(!res.lines.is_empty());
    }

    let cpp = generate(&prog, Language::CPlusPlus)
        .unwrap()
        .lines
        .join("\n");
    assert!(cpp.contains("#include <vector>"), "cpp:\n{cpp}");
    assert!(cpp.contains("#include <algorithm>"), "cpp:\n{cpp}");
    assert!(cpp.contains("#include <numeric>"), "cpp:\n{cpp}");
    assert!(cpp.contains("vector<int> v;"), "cpp:\n{cpp}");
    assert!(cpp.contains("v.push_back(42);"), "cpp:\n{cpp}");
    assert!(cpp.contains("sort(v.begin(), v.end());"), "cpp:\n{cpp}");
    assert!(
        cpp.contains("accumulate(v.begin(), v.end(), 0)"),
        "cpp:\n{cpp}"
    );

    let py = generate(&prog, Language::Python).unwrap().lines.join("\n");
    assert!(py.contains("v.append(42)"), "py:\n{py}");
    assert!(py.contains("v.sort()"), "py:\n{py}");
    assert!(py.contains("sum(v)"), "py:\n{py}");
}
