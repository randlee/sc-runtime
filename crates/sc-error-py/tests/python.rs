//! Python-side behaviour, run by `cargo test` through an embedded interpreter.
use pyo3::prelude::*;
use pyo3::types::PyDict;
use sc_error::standard::ERR_ARGUMENT;

fn run(script: &str) {
    Python::attach(|py| {
        let m = PyModule::new(py, "sc_error").unwrap();
        sc_error_py::register(&m).unwrap();
        let g = PyDict::new(py);
        g.set_item("m", &m).unwrap();
        g.set_item("ERR_ARGUMENT", ERR_ARGUMENT.wire()).unwrap();
        let src = std::ffi::CString::new(script).unwrap();
        if let Err(e) = py.run(&src, Some(&g), None) {
            panic!("python failed: {e}\n{script}");
        }
    });
}

#[test]
fn frozen_class_and_details() {
    run(r#"
e = m.from_json('{"schema":"sc-error/1","code":"A.B","class":"ARGUMENT","severity":"error","message":"m","details":{"k":[1,null]},"hints":["h"],"cause":[]}')
assert type(e).__name__ == "ScError"
assert e.code == "A.B" and e.class_ == "ARGUMENT" and e.severity == "error"
assert e.hints == ["h"]
assert e.details == {"k": [1, None]}
assert not hasattr(e, "class")
for attr in ("code", "class_", "message"):
    try:
        setattr(e, attr, "x")
    except AttributeError:
        pass
    else:
        raise AssertionError("assignment to " + attr + " did not raise")
"#);
}

#[test]
fn bad_input_returns_err_argument_value() {
    run(r#"
for bad in ("not json", "[]", '{"schema":"sc-error/2"}'):
    e = m.from_json(bad)
    assert e.code == ERR_ARGUMENT, e.code
    assert e.class_ == "ARGUMENT"
    assert e.details["argument"]["name"] == "text"
"#);
}

#[test]
fn from_rust_error_keeps_document() {
    let err = sc_error::Error::argument("a", "b", "c").with_hint("first");
    let v = sc_error_py::ScError::from(&err);
    assert_eq!(v.code, ERR_ARGUMENT.wire());
    assert_eq!(v.class, "ARGUMENT");
    Python::attach(|py| {
        let o = Bound::new(py, v).unwrap();
        let json: String = o.call_method0("to_json").unwrap().extract().unwrap();
        assert_eq!(json, err.to_json());
        let d = o.getattr("details").unwrap();
        let name: String = d.get_item("argument").unwrap().get_item("name").unwrap().extract().unwrap();
        assert_eq!(name, "a");
        // from_json round-trips the same document verbatim
        let back = sc_error_py::from_json(&json);
        assert_eq!(back.clone().into_pyobject(py).unwrap().call_method0("to_json").unwrap().extract::<String>().unwrap(), json);
    });
}
