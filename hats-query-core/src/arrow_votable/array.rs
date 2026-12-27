use crate::arrow_votable::VoError;
use crate::arrow_votable::data_type::ArrowDataTypeVoExt as _;
use crate::arrow_votable::error::{
    BuildArraySnafu, CastSnafu, MissingValueSnafu, NotStorageSnafu, VoConversionErrorKind, VoResult,
};
use chrono::{NaiveDate, NaiveTime};
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, FixedSizeListArray, GenericListArray, OffsetSizeTrait, PrimitiveArray,
};
use datafusion::arrow::buffer::{OffsetBuffer, ScalarBuffer};
use datafusion::arrow::compute::{CastOptions, cast_with_options, max, min};
use datafusion::arrow::datatypes::{
    ArrowNativeType as _, ArrowPrimitiveType, ArrowTimestampType, DataType, Date32Type, Int64Type,
    TimeUnit, TimestampMicrosecondType, TimestampMillisecondType, TimestampNanosecondType,
    TimestampSecondType, UInt64Type,
};
use datafusion::arrow::util::display::{ArrayFormatter, FormatOptions};
use itertools::Either;
use snafu::{OptionExt as _, ResultExt as _};
use std::iter::once;
use std::ops::Range;
use std::sync::Arc;

/// UTC as an Arrow timestamp time zone, timezone-aware timestamps are converted to it before
/// formatting, which writes them with "Z".
const ARROW_UTC: &str = "+00:00";

/// Arrow array convertible to the values of a VOTable column.
pub(super) trait ArrowArrayVoExt {
    /// Converts the array to its
    /// [crate::arrow_votable::data_type::ArrowDataTypeVoExt::storage_type].
    ///
    /// Dates and timestamps are formatted by the Arrow cast kernel as DALI timestamps, see
    /// DALI 1.1, Section 3.3.3, with as many fraction digits as needed:
    /// - Date32 dates as "YYYY-MM-DD", Date64 dates as timestamps without time zone, for example
    ///   "2020-01-02T00:00:00"
    /// - timestamps with a time zone, which DALI calls civil values, in UTC with "Z", for
    ///   example "2020-01-02T03:04:05.5Z"
    /// - timestamps without time zone as they are, without "Z", for example
    ///   "2020-01-02T03:04:05.5", because DALI astronomical values never have a time zone
    ///
    /// Dates and timestamps outside years 0000–9999 are an error, DALI timestamps have
    /// four-digit years.
    fn storage_array(&self) -> VoResult<ArrayRef>;
}

impl ArrowArrayVoExt for ArrayRef {
    fn storage_array(&self) -> VoResult<ArrayRef> {
        let data_type = self.data_type();
        match data_type {
            DataType::Dictionary(_key, value) => strict_cast(self, value)?.storage_array(),
            // Arrow timestamp values are UTC whatever the time zone is, which is display-only
            DataType::Timestamp(unit, Some(tz)) if tz.as_ref() != ARROW_UTC => {
                strict_cast(self, &DataType::Timestamp(*unit, Some(ARROW_UTC.into())))?
                    .storage_array()
            }
            // Date64 values should be whole days, but may have time of day, which a cast to
            // Date32 would drop
            DataType::Date64 => {
                strict_cast(self, &DataType::Timestamp(TimeUnit::Millisecond, None))?
                    .storage_array()
            }
            DataType::Date32 => {
                check_dali_date_range(self.as_primitive::<Date32Type>())?;
                strict_cast(self, &DataType::Utf8)
            }
            DataType::Timestamp(unit, _) => {
                match unit {
                    TimeUnit::Second => {
                        check_dali_date_range(self.as_primitive::<TimestampSecondType>())
                    }
                    TimeUnit::Millisecond => {
                        check_dali_date_range(self.as_primitive::<TimestampMillisecondType>())
                    }
                    TimeUnit::Microsecond => {
                        check_dali_date_range(self.as_primitive::<TimestampMicrosecondType>())
                    }
                    TimeUnit::Nanosecond => {
                        check_dali_date_range(self.as_primitive::<TimestampNanosecondType>())
                    }
                }?;
                strict_cast(self, &DataType::Utf8)
            }
            DataType::UInt64 => uint64_storage(self.as_primitive(), once(0..self.len())),
            DataType::List(_) => list_storage(self.as_list::<i32>()),
            DataType::LargeList(_) => list_storage(self.as_list::<i64>()),
            // The cast collects only the elements of the rows, its offsets start at 0
            DataType::ListView(item) => {
                strict_cast(self, &DataType::List(Arc::clone(item)))?.storage_array()
            }
            DataType::LargeListView(item) => {
                strict_cast(self, &DataType::LargeList(Arc::clone(item)))?.storage_array()
            }
            // A fixed-size list slice slices its child array too
            DataType::FixedSizeList(..) => {
                let storage = data_type.storage_type()?;
                let DataType::FixedSizeList(item, size) = storage else {
                    return NotStorageSnafu { data_type: storage }.fail();
                };
                let list = self.as_fixed_size_list();
                let length = size.as_usize();
                let valid_elements =
                    valid_rows(list).map(|rows| rows.start * length..rows.end * length);
                let values = elements_storage(list.values(), valid_elements)
                    .map_err(VoError::in_array_element)?;
                let storage =
                    FixedSizeListArray::try_new(item, size, values, list.nulls().cloned())
                        .context(BuildArraySnafu {
                            data_type: data_type.clone(),
                        })?;
                Ok(Arc::new(storage))
            }
            _ => {
                let storage = data_type.storage_type()?;
                if &storage == data_type {
                    return Ok(Arc::clone(self));
                }
                strict_cast(self, &storage)
            }
        }
    }
}

/// Converts a list or a large list to its
/// [crate::arrow_votable::data_type::ArrowDataTypeVoExt::storage_type], a list of the same
/// offset type.
///
/// A list slice shares the whole child array, only the elements of its rows are converted.
fn list_storage<O: OffsetSizeTrait>(list: &GenericListArray<O>) -> VoResult<ArrayRef> {
    let storage = list.data_type().storage_type()?;
    let (DataType::List(item) | DataType::LargeList(item)) = storage else {
        return NotStorageSnafu { data_type: storage }.fail();
    };
    let offsets = list.offsets();
    let first = offsets[0].as_usize();
    let last = offsets[offsets.len() - 1].as_usize();
    let valid_elements = valid_rows(list)
        .map(|rows| offsets[rows.start].as_usize() - first..offsets[rows.end].as_usize() - first);
    let values = elements_storage(&list.values().slice(first, last - first), valid_elements)
        .map_err(VoError::in_array_element)?;
    // Offsets into the elements of the rows
    let offsets = if first == 0 {
        offsets.clone()
    } else {
        OffsetBuffer::new(offsets.iter().map(|offset| *offset - offsets[0]).collect())
    };
    let storage = GenericListArray::<O>::try_new(item, offsets, values, list.nulls().cloned())
        .context(BuildArraySnafu {
            data_type: list.data_type().clone(),
        })?;
    Ok(Arc::new(storage))
}

/// Ranges of consecutive non-null rows of an array.
fn valid_rows(array: &dyn Array) -> impl Iterator<Item = Range<usize>> {
    match array.nulls() {
        Some(nulls) => Either::Left(nulls.valid_slices().map(|(start, end)| start..end)),
        None => Either::Right(once(0..array.len())),
    }
}

/// Converts the child array of a list to its
/// [crate::arrow_votable::data_type::ArrowDataTypeVoExt::storage_type].
///
/// `valid` are the ranges of elements of non-null rows. Elements of null rows are arbitrary, so
/// they are not checked, and their converted values are arbitrary too.
fn elements_storage(
    values: &ArrayRef,
    valid: impl Iterator<Item = Range<usize>>,
) -> VoResult<ArrayRef> {
    match values.data_type() {
        DataType::Dictionary(_key, value) => elements_storage(&strict_cast(values, value)?, valid),
        DataType::UInt64 => uint64_storage(values.as_primitive(), valid),
        // Conversion of other numeric and boolean types never fails because of a value
        _ => values.storage_array(),
    }
}

/// Reinterprets uint64 values as int64 without copying them, failing if a non-null value in the
/// `valid` ranges is above the int64 maximum.
fn uint64_storage(
    array: &PrimitiveArray<UInt64Type>,
    valid: impl Iterator<Item = Range<usize>>,
) -> VoResult<ArrayRef> {
    let largest = valid
        .filter_map(|range| max(&array.slice(range.start, range.len())))
        .max();
    if let Some(value) = largest
        && i64::try_from(value).is_err()
    {
        return Err(VoConversionErrorKind::LongOverflow(value).into());
    }
    // Values up to the int64 maximum have the same bytes in both types
    let values = ScalarBuffer::from(array.values().inner().clone());
    let storage = PrimitiveArray::<Int64Type>::try_new(values, array.nulls().cloned()).context(
        BuildArraySnafu {
            data_type: DataType::UInt64,
        },
    )?;
    Ok(Arc::new(storage))
}

/// Checks that Date32 or timestamp values are in years 0000–9999, which DALI timestamps can
/// represent, see DALI 1.1, Section 3.3.3.
fn check_dali_date_range<T: DaliDateRange>(array: &PrimitiveArray<T>) -> VoResult<()> {
    // Nanosecond timestamps can't hold these years, all their values are in years 1677–2262
    let Some(range) = T::dali_date_range() else {
        return Ok(());
    };
    let outside = match (min(array), max(array)) {
        (Some(lowest), _) if !range.contains(&lowest) => lowest,
        (_, Some(highest)) if !range.contains(&highest) => highest,
        // All values are in these years, or null
        _ => return Ok(()),
    };
    let i = array
        .iter()
        .position(|value| value == Some(outside))
        .context(MissingValueSnafu {
            value: format!("{outside:?}"),
        })?;
    let formatted = ArrayFormatter::try_new(array, &FormatOptions::new())
        .and_then(|formatter| formatter.value(i).try_to_string())
        // Values beyond the range of Arrow formatting
        .unwrap_or_else(|_| format!("{:?} {} since 1970-01-01", array.value(i), T::UNIT));
    Err(VoConversionErrorKind::YearOutOfRange(formatted).into())
}

/// Arrow date or timestamp type, with values limited to years 0000–9999 in DALI timestamps.
trait DaliDateRange: ArrowPrimitiveType {
    /// Unit of the values, counted since 1970-01-01, e.g. "days".
    const UNIT: &'static str;

    /// Values of years 0000–9999, [None] if the type can't hold them.
    fn dali_date_range() -> Option<Range<Self::Native>>;
}

impl DaliDateRange for Date32Type {
    const UNIT: &'static str = "days";

    fn dali_date_range() -> Option<Range<i32>> {
        let first_day = |year| NaiveDate::from_ymd_opt(year, 1, 1).map(Self::from_naive_date);
        Some(first_day(0)?..first_day(10_000)?)
    }
}

impl DaliDateRange for TimestampSecondType {
    const UNIT: &'static str = "seconds";

    fn dali_date_range() -> Option<Range<i64>> {
        timestamp_dali_date_range::<Self>()
    }
}

impl DaliDateRange for TimestampMillisecondType {
    const UNIT: &'static str = "milliseconds";

    fn dali_date_range() -> Option<Range<i64>> {
        timestamp_dali_date_range::<Self>()
    }
}

impl DaliDateRange for TimestampMicrosecondType {
    const UNIT: &'static str = "microseconds";

    fn dali_date_range() -> Option<Range<i64>> {
        timestamp_dali_date_range::<Self>()
    }
}

impl DaliDateRange for TimestampNanosecondType {
    const UNIT: &'static str = "nanoseconds";

    fn dali_date_range() -> Option<Range<i64>> {
        timestamp_dali_date_range::<Self>()
    }
}

/// [DaliDateRange::dali_date_range] of a timestamp type.
fn timestamp_dali_date_range<T: ArrowTimestampType>() -> Option<Range<i64>> {
    let first_midnight = |year| {
        let midnight = NaiveDate::from_ymd_opt(year, 1, 1)?.and_time(NaiveTime::MIN);
        T::from_naive_datetime(midnight, None)
    };
    Some(first_midnight(0)?..first_midnight(10_000)?)
}

/// Casts an array, failing on values which can't be converted, instead of replacing them with
/// nulls or, for formatted temporal values, with error messages.
fn strict_cast(array: &ArrayRef, to: &DataType) -> VoResult<ArrayRef> {
    let options = CastOptions {
        safe: false,
        format_options: FormatOptions::new().with_display_error(false),
    };
    cast_with_options(array, to, &options).context(CastSnafu {
        from: array.data_type().clone(),
        to: to.clone(),
    })
}

#[cfg(test)]
#[path = "array_tests.rs"]
mod tests;
