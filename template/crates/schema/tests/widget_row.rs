use sc_storage::{StorageRow, StorageValue};
use schema::{WIDGETS_TABLE, WidgetId, WidgetRow};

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
        WidgetRow::decode(vec![StorageValue::Text("abc".to_owned()), StorageValue::Text("lower".to_owned())]).unwrap(),
        WidgetRow::decode(vec![StorageValue::Text("ABC".to_owned()), StorageValue::Text("upper".to_owned())]).unwrap()
    );
}
