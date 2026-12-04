#![cfg(test)]

//! Render every current operator/value shape against the frozen backend SQL.
use sc_storage::{
    Condition, Filter, FilterOperator as Op, StorageValue as V,
    conformance::{Item, Pair},
};

pub(crate) fn cases() -> Vec<Filter> {
    let condition = |op, values| Condition::new::<Item>("score", op, values).unwrap();
    let mut cases = vec![Filter::new(vec![]).unwrap()];
    let values = [
        V::Null,
        V::Integer(30),
        V::Integer(i64::MIN),
        V::Real(1.25),
        V::Text("Bé'\"`".into()),
        V::Blob(vec![0, 255]),
    ];
    for op in [Op::Eq, Op::Lt, Op::Le, Op::Gt, Op::Ge, Op::In] {
        for value in &values {
            cases.push(Filter::new(vec![condition(op, vec![value.clone()])]).unwrap());
        }
    }
    for op in [Op::IsNull, Op::IsNotNull, Op::In] {
        cases.push(Filter::new(vec![condition(op, vec![])]).unwrap());
    }
    // The remaining concrete filters from the shared conformance suite.
    cases.push(Filter::new(vec![condition(Op::Ge, vec![V::Integer(20)])]).unwrap());
    cases.push(
        Filter::new(vec![
            condition(Op::Gt, vec![V::Integer(10)]),
            condition(Op::Lt, vec![V::Integer(50)]),
        ])
        .unwrap(),
    );
    cases.push(
        Filter::new(vec![condition(
            Op::In,
            vec![V::Integer(10), V::Integer(50), V::Integer(99)],
        )])
        .unwrap(),
    );
    for (op, label) in [(Op::Gt, "Z"), (Op::Eq, "b")] {
        cases.push(
            Filter::new(vec![
                Condition::new::<Item>("label", op, vec![V::Text(label.into())]).unwrap(),
            ])
            .unwrap(),
        );
    }
    cases.push(
        Filter::new(vec![
            Condition::new::<Pair>("tenant", Op::Eq, vec![V::Text("north".into())]).unwrap(),
        ])
        .unwrap(),
    );
    cases.push(Filter::new(vec![condition(Op::In, values.to_vec())]).unwrap());
    cases.push(Filter::new(vec![condition(Op::In, vec![V::Integer(7); 1000])]).unwrap());
    cases.push(
        Filter::new(vec![
            condition(Op::Eq, vec![V::Integer(1)]),
            Condition::new::<Item>("label", Op::Gt, vec![V::Text("Z".into())]).unwrap(),
            condition(Op::IsNotNull, vec![]),
        ])
        .unwrap(),
    );
    cases
}

// A compact permanent SQL contract; the wider cases above also check rendering.
pub(crate) fn fixed_cases() -> [Filter; 6] {
    let condition = |op, values| Condition::new::<Item>("score", op, values).unwrap();
    [
        Filter::new(vec![]).unwrap(),
        Filter::new(vec![
            Condition::new::<Item>("label", Op::Eq, vec![V::Text("b".into())]).unwrap(),
        ])
        .unwrap(),
        Filter::new(vec![condition(
            Op::In,
            vec![V::Integer(10), V::Integer(50), V::Integer(99)],
        )])
        .unwrap(),
        Filter::new(vec![condition(Op::In, vec![])]).unwrap(),
        Filter::new(vec![condition(Op::IsNull, vec![])]).unwrap(),
        Filter::new(vec![
            condition(Op::Eq, vec![V::Integer(1)]),
            Condition::new::<Item>("label", Op::Gt, vec![V::Text("Z".into())]).unwrap(),
            condition(Op::IsNotNull, vec![]),
        ])
        .unwrap(),
    ]
}
