use sc_storage::{StorageRow, StorageValue};
use schema::{WIDGETS_TABLE, WidgetId, WidgetRow};
use std::path::Path;

#[test]
fn architecture_lists_adr_run_0305_once() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/architecture.md");
    if !path.is_file() {
        return;
    }
    let text = std::fs::read_to_string(path).expect("architecture");
    let headings = text
        .lines()
        .filter(|line| line.starts_with("## ADR-RUN-0305:"))
        .count();
    assert_eq!(headings, 1);
}

#[test]
fn widget_row_uses_scalar_id_and_round_trips_without_folding_case() {
    assert_eq!(WidgetRow::TABLE, WIDGETS_TABLE);
    assert_eq!(WidgetRow::KEY_COLUMNS, ["id"]);
    let lower = WidgetRow {
        id: WidgetId::from_column("abc"),
        name: "lower".to_owned(),
    };
    let upper = WidgetRow {
        id: WidgetId::from_column("ABC"),
        name: "upper".to_owned(),
    };
    assert_eq!(WidgetRow::decode(lower.encode().unwrap()).unwrap(), lower);
    assert_eq!(WidgetRow::decode(upper.encode().unwrap()).unwrap(), upper);
    assert_ne!(
        WidgetRow::decode(vec![
            StorageValue::Text("abc".to_owned()),
            StorageValue::Text("lower".to_owned())
        ])
        .unwrap(),
        WidgetRow::decode(vec![
            StorageValue::Text("ABC".to_owned()),
            StorageValue::Text("upper".to_owned())
        ])
        .unwrap()
    );
}
