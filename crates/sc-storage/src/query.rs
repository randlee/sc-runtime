use crate::{StorageError, StorageRow, StorageValue, validate_row_type};

/// Operators of the initial bounded query contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FilterOperator {
    /// Equal. A null operand matches nothing.
    Eq,
    /// Less than.
    Lt,
    /// Less than or equal.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal.
    Ge,
    /// Member of the operand list; an empty list matches nothing.
    In,
    /// The stored column is null; takes no operand.
    IsNull,
    /// The stored column is not null; takes no operand.
    IsNotNull,
}

/// Checked condition with private representation.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    column: String,
    operator: FilterOperator,
    values: Vec<StorageValue>,
}

impl Condition {
    /// Builds a condition for a row type. Comparisons take one value, In any
    /// number, and IsNull/IsNotNull none.
    ///
    /// # Errors
    /// Returns the recorded row/column/value or filter-size validation error.
    pub fn new<T: StorageRow>(
        column: impl Into<String>,
        operator: FilterOperator,
        values: Vec<StorageValue>,
    ) -> Result<Self, StorageError> {
        let condition = Self {
            column: column.into(),
            operator,
            values,
        };
        condition.validate::<T>()?;
        Ok(condition)
    }

    /// Builds a null test without a bound operand.
    ///
    /// # Errors
    /// Returns the recorded row-description or unknown-column error.
    pub fn is_null<T: StorageRow>(column: impl Into<String>) -> Result<Self, StorageError> {
        Self::new::<T>(column, FilterOperator::IsNull, Vec::new())
    }

    /// Builds a non-null test without a bound operand.
    ///
    /// # Errors
    /// Returns the recorded row-description or unknown-column error.
    pub fn is_not_null<T: StorageRow>(column: impl Into<String>) -> Result<Self, StorageError> {
        Self::new::<T>(column, FilterOperator::IsNotNull, Vec::new())
    }

    /// Column identifier, never SQL text.
    #[must_use]
    pub fn column(&self) -> &str {
        &self.column
    }
    /// Comparison or null-test operator.
    #[must_use]
    pub const fn operator(&self) -> FilterOperator {
        self.operator
    }
    /// Bound operands in their original order.
    #[must_use]
    pub fn values(&self) -> &[StorageValue] {
        &self.values
    }

    fn validate<T: StorageRow>(&self) -> Result<(), StorageError> {
        check_column::<T>(&self.column)?;
        let valid = match self.operator {
            FilterOperator::In => true,
            FilterOperator::IsNull | FilterOperator::IsNotNull => self.values.is_empty(),
            _ => self.values.len() == 1,
        };
        if !valid {
            return Err(StorageError::invalid(
                "STO.INVALID_VALUE",
                "operator operand count is invalid",
            ));
        }
        check_size(self.values.len())?;
        self.values.iter().try_for_each(StorageValue::validate)
    }
}

/// AND of checked conditions. An empty filter selects every row.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    conditions: Vec<Condition>,
}

impl Filter {
    /// Builds a filter with at most 1,000 bound values in total.
    ///
    /// # Errors
    /// Returns `STO.FILTER_TOO_LARGE` if the combined operands exceed that bound.
    pub fn new(conditions: Vec<Condition>) -> Result<Self, StorageError> {
        let filter = Self { conditions };
        check_size(filter.conditions.iter().fold(0usize, |count, condition| {
            count.saturating_add(condition.values.len())
        }))?;
        Ok(filter)
    }

    /// Conditions of this AND filter.
    #[must_use]
    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }

    /// Rechecks column membership for the row type used in a storage call.
    ///
    /// # Errors
    /// Returns the recorded row/column/value or filter-size validation error.
    pub fn validate<T: StorageRow>(&self) -> Result<(), StorageError> {
        validate_row_type::<T>()?;
        self.conditions
            .iter()
            .try_for_each(Condition::validate::<T>)
    }
}

/// One required order; ties use the row's ascending full key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    column: String,
    descending: bool,
}

impl Order {
    /// Builds a checked order; false is ascending, true descending.
    ///
    /// # Errors
    /// Returns `STO.INVALID_ROW_TYPE` or `STO.UNKNOWN_COLUMN`.
    pub fn new<T: StorageRow>(
        column: impl Into<String>,
        descending: bool,
    ) -> Result<Self, StorageError> {
        let order = Self {
            column: column.into(),
            descending,
        };
        order.validate::<T>()?;
        Ok(order)
    }
    /// Order-column identifier.
    #[must_use]
    pub fn column(&self) -> &str {
        &self.column
    }
    /// Whether to reverse the primary order. Full-key ties still sort ascending.
    #[must_use]
    pub const fn is_descending(&self) -> bool {
        self.descending
    }
    /// Rechecks order-column membership for the row type of a storage call.
    ///
    /// # Errors
    /// Returns `STO.INVALID_ROW_TYPE` or `STO.UNKNOWN_COLUMN`.
    pub fn validate<T: StorageRow>(&self) -> Result<(), StorageError> {
        check_column::<T>(&self.column)
    }
}

fn check_column<T: StorageRow>(column: &str) -> Result<(), StorageError> {
    validate_row_type::<T>()?;
    if !T::COLUMNS.contains(&column) {
        return Err(StorageError::invalid(
            "STO.UNKNOWN_COLUMN",
            "column is absent from the row description",
        ));
    }
    Ok(())
}

fn check_size(count: usize) -> Result<(), StorageError> {
    if count > 1000 {
        return Err(StorageError::invalid(
            "STO.FILTER_TOO_LARGE",
            "filter exceeds 1,000 column values",
        ));
    }
    Ok(())
}
