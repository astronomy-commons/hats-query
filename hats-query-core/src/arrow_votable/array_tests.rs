//! Unit tests of [`crate::arrow_votable::array`].

use super::*;
use datafusion::arrow::array::{
    Date32Array, Date64Array, Decimal128Array, DictionaryArray, Float16Array, Int8Array,
    Int16Array, Int32Array, Int64Array, LargeListArray, LargeListViewArray, ListArray,
    TimestampMillisecondArray, TimestampNanosecondArray, TimestampSecondArray, UInt16Array,
    UInt64Array,
};
use datafusion::arrow::buffer::NullBuffer;
use datafusion::arrow::datatypes::{
    Field, FieldRef, Float32Type, Float64Type, Int16Type, Int32Type,
};
use half::f16;

fn strings(array: ArrayRef) -> Vec<Option<String>> {
    let storage = array.storage_array().unwrap();
    assert_eq!(storage.data_type(), &DataType::Utf8);
    storage
        .as_string::<i32>()
        .iter()
        .map(|value| value.map(String::from))
        .collect()
}

#[test]
fn unchanged() {
    let array: ArrayRef = Arc::new(Int32Array::from(vec![Some(1), None]));
    let storage = array.storage_array().unwrap();
    assert!(Arc::ptr_eq(&array, &storage));
}

#[test]
fn widened() {
    let array: ArrayRef = Arc::new(Int8Array::from(vec![Some(-128), None]));
    let storage = array.storage_array().unwrap();
    assert_eq!(storage.data_type(), &DataType::Int16);
    assert_eq!(
        storage.as_primitive::<Int16Type>(),
        &Int16Array::from(vec![Some(-128), None])
    );

    let array: ArrayRef = Arc::new(Float16Array::from(vec![f16::from_f32(0.5)]));
    let storage = array.storage_array().unwrap();
    assert_eq!(storage.as_primitive::<Float32Type>().value(0), 0.5);
}

#[test]
fn uint64_overflow() {
    let array: ArrayRef = Arc::new(UInt64Array::from(vec![i64::MAX as u64]));
    assert_eq!(array.storage_array().unwrap().data_type(), &DataType::Int64);

    // The error tells the largest value
    let array: ArrayRef = Arc::new(UInt64Array::from(vec![
        Some(i64::MAX as u64 + 1),
        None,
        Some(u64::MAX),
    ]));
    let error = array.storage_array().unwrap_err().to_string();
    assert!(error.contains("value 18446744073709551615"), "{error}");
}

#[test]
fn list_slice() {
    // The first row, outside the slice, has a value above the maximum of VOTable long
    let list: ArrayRef = Arc::new(ListArray::new(
        Arc::new(Field::new_list_field(DataType::UInt64, true)),
        OffsetBuffer::from_lengths([1, 2, 0]),
        Arc::new(UInt64Array::from(vec![u64::MAX, 1, 2])),
        Some(NullBuffer::from(vec![true, true, false])),
    ));
    let error = list.storage_array().unwrap_err().to_string();
    assert!(
        error.contains("array element 18446744073709551615"),
        "{error}"
    );

    let storage = list.slice(1, 2).storage_array().unwrap();
    assert_eq!(
        storage.as_list::<i32>(),
        &ListArray::new(
            Arc::new(Field::new_list_field(DataType::Int64, true)),
            OffsetBuffer::from_lengths([2, 0]),
            Arc::new(Int64Array::from(vec![1, 2])),
            Some(NullBuffer::from(vec![true, false])),
        )
    );
}

/// Lists of all types with rows `[1, 2], null, [3, 4]`, where the null row has elements.
fn lists_with_null_row(item: &FieldRef, values: &ArrayRef) -> Vec<ArrayRef> {
    let nulls = Some(NullBuffer::from(vec![true, false, true]));
    vec![
        Arc::new(ListArray::new(
            Arc::clone(item),
            OffsetBuffer::from_lengths([2, 2, 2]),
            Arc::clone(values),
            nulls.clone(),
        )),
        Arc::new(LargeListArray::new(
            Arc::clone(item),
            OffsetBuffer::from_lengths([2, 2, 2]),
            Arc::clone(values),
            nulls.clone(),
        )),
        Arc::new(LargeListViewArray::new(
            Arc::clone(item),
            ScalarBuffer::from(vec![0, 2, 4]),
            ScalarBuffer::from(vec![2, 2, 2]),
            Arc::clone(values),
            nulls.clone(),
        )),
        Arc::new(FixedSizeListArray::new(
            Arc::clone(item),
            2,
            Arc::clone(values),
            nulls,
        )),
    ]
}

/// Elements of a row of a list storage array, [None] for a null row.
fn int64_row(storage: &ArrayRef, i: usize) -> Option<Vec<i64>> {
    let row = match storage.data_type() {
        DataType::List(_) => storage.as_list::<i32>().value(i),
        DataType::LargeList(_) => storage.as_list::<i64>().value(i),
        _ => storage.as_fixed_size_list().value(i),
    };
    storage
        .is_valid(i)
        .then(|| row.as_primitive::<Int64Type>().values().to_vec())
}

/// Elements of null rows are arbitrary and not checked.
#[test]
fn uint64_overflow_in_null_row() {
    let plain: ArrayRef = Arc::new(UInt64Array::from(vec![1, 2, u64::MAX, u64::MAX, 3, 4]));
    let dictionary: ArrayRef = Arc::new(
        DictionaryArray::<Int32Type>::try_new(
            Int32Array::from(vec![0, 1, 4, 4, 2, 3]),
            Arc::new(UInt64Array::from(vec![1, 2, 3, 4, u64::MAX])),
        )
        .unwrap(),
    );
    for (values, nullable) in [(&plain, true), (&plain, false), (&dictionary, false)] {
        let item = Arc::new(Field::new_list_field(values.data_type().clone(), nullable));
        for list in lists_with_null_row(&item, values) {
            let storage = list.storage_array().unwrap();
            assert_eq!(
                storage.data_type(),
                &list.data_type().storage_type().unwrap()
            );
            let rows: Vec<_> = (0..3).map(|i| int64_row(&storage, i)).collect();
            assert_eq!(
                rows,
                [Some(vec![1, 2]), None, Some(vec![3, 4])],
                "{:?}",
                list.data_type()
            );

            // The null row is the first one of the slice
            let storage = list.slice(1, 2).storage_array().unwrap();
            let rows: Vec<_> = (0..2).map(|i| int64_row(&storage, i)).collect();
            assert_eq!(rows, [None, Some(vec![3, 4])], "{:?}", list.data_type());
        }
    }
}

/// Valid rows are checked, also when they follow a null row.
#[test]
fn uint64_overflow_after_null_row() {
    let values: ArrayRef = Arc::new(UInt64Array::from(vec![
        1,
        2,
        u64::MAX,
        u64::MAX,
        3,
        u64::MAX - 1,
    ]));
    let item = Arc::new(Field::new_list_field(DataType::UInt64, false));
    for list in lists_with_null_row(&item, &values) {
        let error = list.storage_array().unwrap_err().to_string();
        assert!(
            error.contains("array element 18446744073709551614"),
            "{:?}: {error}",
            list.data_type()
        );
    }
}

/// Unsigned and signed long values share the buffer.
#[test]
fn uint64_not_copied() {
    let values: ArrayRef = Arc::new(UInt64Array::from(vec![1, 2, u64::MAX, u64::MAX, 3, 4]));
    let values_ptr = values
        .as_primitive::<UInt64Type>()
        .values()
        .inner()
        .as_ptr();
    let item = Arc::new(Field::new_list_field(DataType::UInt64, false));
    let list: ArrayRef = Arc::new(ListArray::new(
        item,
        OffsetBuffer::from_lengths([2, 2, 2]),
        values,
        Some(NullBuffer::from(vec![true, false, true])),
    ));
    let storage = list.storage_array().unwrap();
    let elements = storage.as_list::<i32>().values();
    assert_eq!(
        elements
            .as_primitive::<Int64Type>()
            .values()
            .inner()
            .as_ptr(),
        values_ptr
    );
}

#[test]
fn list_offsets_from_zero() {
    let list: ArrayRef = Arc::new(ListArray::new(
        Arc::new(Field::new_list_field(DataType::Int8, true)),
        OffsetBuffer::from_lengths([1, 2]),
        Arc::new(Int8Array::from(vec![1, 2, 3])),
        None,
    ));
    let slice = list.slice(0, 1);
    let storage = slice.storage_array().unwrap();
    assert_eq!(
        storage.as_list::<i32>(),
        &ListArray::new(
            Arc::new(Field::new_list_field(DataType::Int16, true)),
            OffsetBuffer::from_lengths([1]),
            Arc::new(Int16Array::from(vec![1])),
            None,
        )
    );
    // The offsets buffer is shared, not copied
    let offsets_ptr = |array: &ArrayRef| array.as_list::<i32>().offsets().inner().as_ptr();
    assert_eq!(offsets_ptr(&storage), offsets_ptr(&slice));
}

#[test]
fn large_list_view_slice() {
    // Rows out of order, the last one outside the slice
    let list: ArrayRef = Arc::new(LargeListViewArray::new(
        Arc::new(Field::new_list_field(DataType::Int8, true)),
        ScalarBuffer::from(vec![2, 0, 1]),
        ScalarBuffer::from(vec![1, 2, 1]),
        Arc::new(Int8Array::from(vec![Some(1), None, Some(-128)])),
        None,
    ));
    let storage = list.slice(0, 2).storage_array().unwrap();
    assert_eq!(
        storage.as_list::<i64>(),
        &LargeListArray::new(
            Arc::new(Field::new_list_field(DataType::Int16, true)),
            OffsetBuffer::from_lengths([1, 2]),
            Arc::new(Int16Array::from(vec![Some(-128), Some(1), None])),
            None,
        )
    );
}

#[test]
fn large_list_slice() {
    let list: ArrayRef = Arc::new(LargeListArray::new(
        Arc::new(Field::new_list_field(DataType::Int8, true)),
        OffsetBuffer::from_lengths([1, 2]),
        Arc::new(Int8Array::from(vec![Some(1), None, Some(-128)])),
        None,
    ));
    let storage = list.slice(1, 1).storage_array().unwrap();
    assert_eq!(
        storage.as_list::<i64>(),
        &LargeListArray::new(
            Arc::new(Field::new_list_field(DataType::Int16, true)),
            OffsetBuffer::from_lengths([2]),
            Arc::new(Int16Array::from(vec![None, Some(-128)])),
            None,
        )
    );
}

#[test]
fn fixed_size_list_slice() {
    let list: ArrayRef = Arc::new(FixedSizeListArray::new(
        Arc::new(Field::new_list_field(DataType::UInt16, false)),
        2,
        Arc::new(UInt16Array::from(vec![1, 2, 65_535, 4])),
        None,
    ));
    let storage = list.slice(1, 1).storage_array().unwrap();
    assert_eq!(
        storage.as_fixed_size_list(),
        &FixedSizeListArray::new(
            Arc::new(Field::new_list_field(DataType::Int32, false)),
            2,
            Arc::new(Int32Array::from(vec![65_535, 4])),
            None,
        )
    );
}

#[test]
fn dictionary() {
    let array: ArrayRef = Arc::new(
        DictionaryArray::<Int32Type>::try_new(
            Int32Array::from(vec![Some(1), None, Some(0)]),
            Arc::new(Date32Array::from(vec![0, 1])),
        )
        .unwrap(),
    );
    assert_eq!(
        strings(array),
        [Some("1970-01-02".into()), None, Some("1970-01-01".into())]
    );
}

#[test]
fn dates() {
    let array: ArrayRef = Arc::new(Date32Array::from(vec![Some(20_000), None, Some(-1)]));
    assert_eq!(
        strings(array),
        [Some("2024-10-04".into()), None, Some("1969-12-31".into())]
    );

    // Date64 keeps the time of day of values which aren't whole days
    let array: ArrayRef = Arc::new(Date64Array::from(vec![86_400_000, 86_401_500]));
    assert_eq!(
        strings(array),
        [
            Some("1970-01-02T00:00:00".into()),
            Some("1970-01-02T00:00:01.500".into())
        ]
    );
}

/// Converts decimals to their float storage, checks the type and that the decimals are
/// restored from the floats exactly.
fn assert_decimals_round_trip(values: &[i128], precision: u8, scale: i8, expected: DataType) {
    let decimals = Decimal128Array::from(values.to_vec())
        .with_precision_and_scale(precision, scale)
        .unwrap();
    let array: ArrayRef = Arc::new(decimals);
    let storage = array.storage_array().unwrap();
    assert_eq!(storage.data_type(), &expected);
    let floats: Vec<f64> = match storage.data_type() {
        DataType::Float32 => storage
            .as_primitive::<Float32Type>()
            .values()
            .iter()
            .map(|&value| f64::from(value))
            .collect(),
        _ => storage.as_primitive::<Float64Type>().values().to_vec(),
    };
    for (&value, float) in values.iter().zip(floats) {
        let restored = if scale >= 0 {
            float * 10_f64.powi(scale.into())
        } else {
            float / 10_f64.powi((-scale).into())
        };
        assert_eq!(
            restored.round() as i128,
            value,
            "Decimal({precision}, {scale}) {value} -> {float:e}"
        );
    }
}

#[test]
fn decimals_to_float32() {
    let values: Vec<i128> = (-999_999..=999_999).step_by(7).collect();
    for scale in [-32, 0, 3, 6] {
        assert_decimals_round_trip(&values, 6, scale, DataType::Float32);
    }
}

#[test]
fn decimals_to_float64() {
    // Pseudo-random values with up to 15 digits, and the extremes
    let mut values = vec![0, 1, -1, 999_999_999_999_999, -999_999_999_999_999];
    let mut state: u64 = 1;
    for _ in 0..100_000 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let value = i128::from(state >> 11) % 1_000_000_000_000_000;
        values.push(if state & 1 == 0 { value } else { -value });
    }
    for scale in [0, 5, 15] {
        assert_decimals_round_trip(&values, 15, scale, DataType::Float64);
    }
}

/// Timestamps without time zone are written without "Z".
#[test]
fn timestamps() {
    let array: ArrayRef = Arc::new(TimestampSecondArray::from(vec![Some(1), None]));
    assert_eq!(strings(array), [Some("1970-01-01T00:00:01".into()), None]);

    let array: ArrayRef = Arc::new(TimestampMillisecondArray::from(vec![1_500]));
    assert_eq!(strings(array), [Some("1970-01-01T00:00:01.500".into())]);

    // As many fraction digits as needed, whatever the unit is
    let array: ArrayRef = Arc::new(TimestampNanosecondArray::from(vec![
        1_000_000_000,
        1_000_000_001,
    ]));
    assert_eq!(
        strings(array),
        [
            Some("1970-01-01T00:00:01".into()),
            Some("1970-01-01T00:00:01.000000001".into())
        ]
    );
}

/// Timestamps with time zone are written in UTC with "Z", Arrow values are UTC whatever the
/// time zone is.
#[test]
fn timestamps_with_time_zone() {
    for tz in ["+00:00", "+02:00", "UTC", "Europe/Paris"] {
        let array: ArrayRef =
            Arc::new(TimestampSecondArray::from(vec![Some(1), None]).with_timezone(tz));
        assert_eq!(
            strings(array),
            [Some("1970-01-01T00:00:01Z".into()), None],
            "{tz}"
        );
    }

    let array: ArrayRef =
        Arc::new(TimestampNanosecondArray::from(vec![1_000_000_001]).with_timezone("+02:00"));
    assert_eq!(
        strings(array),
        [Some("1970-01-01T00:00:01.000000001Z".into())]
    );
}

/// Days and seconds of 0000-01-01 and 10000-01-01 since the Unix epoch.
const DAY_0000: i32 = -719_528;
const DAY_10000: i32 = 2_932_897;
const SECOND_0000: i64 = -62_167_219_200;
const SECOND_10000: i64 = 253_402_300_800;

#[test]
fn dali_years() {
    let array: ArrayRef = Arc::new(Date32Array::from(vec![
        Some(DAY_0000),
        None,
        Some(DAY_10000 - 1),
    ]));
    assert_eq!(
        strings(array),
        [Some("0000-01-01".into()), None, Some("9999-12-31".into())]
    );

    let array: ArrayRef = Arc::new(TimestampSecondArray::from(vec![
        SECOND_0000,
        SECOND_10000 - 1,
    ]));
    assert_eq!(
        strings(array),
        [
            Some("0000-01-01T00:00:00".into()),
            Some("9999-12-31T23:59:59".into())
        ]
    );

    let array: ArrayRef = Arc::new(TimestampMillisecondArray::from(vec![
        SECOND_10000 * 1000 - 1,
    ]));
    assert_eq!(strings(array), [Some("9999-12-31T23:59:59.999".into())]);

    // Years are checked in UTC, which is written
    let array: ArrayRef =
        Arc::new(TimestampSecondArray::from(vec![SECOND_10000 - 3600]).with_timezone("+02:00"));
    assert_eq!(strings(array), [Some("9999-12-31T23:00:00Z".into())]);
}

/// The error tells the offending value, as Arrow formats it.
#[test]
fn outside_dali_years_value() {
    let array: ArrayRef = Arc::new(
        TimestampSecondArray::from(vec![Some(0), None, Some(SECOND_10000)]).with_timezone("+02:00"),
    );
    let error = array.storage_array().unwrap_err().to_string();
    assert!(error.contains("value +10000-01-01T00:00:00Z"), "{error}");

    let array: ArrayRef = Arc::new(Date32Array::from(vec![DAY_0000 - 1]));
    let error = array.storage_array().unwrap_err().to_string();
    assert!(error.contains("value -0001-12-31"), "{error}");

    // Beyond the years Arrow formats
    let array: ArrayRef = Arc::new(Date32Array::from(vec![i32::MAX]));
    let error = array.storage_array().unwrap_err().to_string();
    assert!(
        error.contains("value 2147483647 days since 1970-01-01 outside"),
        "{error}"
    );
}

/// Values under nulls are arbitrary and not checked.
#[test]
fn outside_dali_years_under_null() {
    let array = TimestampSecondArray::new(
        ScalarBuffer::from(vec![0, SECOND_10000]),
        Some(NullBuffer::from(vec![true, false])),
    );
    assert_eq!(
        strings(Arc::new(array)),
        [Some("1970-01-01T00:00:00".into()), None]
    );
}

#[test]
fn outside_dali_years() {
    let arrays: Vec<ArrayRef> = vec![
        Arc::new(Date32Array::from(vec![Some(0), None, Some(DAY_10000)])),
        Arc::new(Date32Array::from(vec![DAY_0000 - 1])),
        Arc::new(Date64Array::from(vec![SECOND_10000 * 1000])),
        Arc::new(Date64Array::from(vec![(SECOND_0000 - 1) * 1000])),
        Arc::new(TimestampSecondArray::from(vec![SECOND_10000])),
        Arc::new(TimestampSecondArray::from(vec![SECOND_0000 - 1])),
        Arc::new(TimestampMillisecondArray::from(vec![SECOND_10000 * 1000])),
        Arc::new(TimestampSecondArray::from(vec![SECOND_10000]).with_timezone("+02:00")),
    ];
    for array in arrays {
        let result = array.storage_array();
        assert!(
            matches!(&result, Err(e) if e.to_string().contains("outside years 0000-9999")),
            "{array:?}: {result:?}"
        );
    }
}

#[test]
fn timestamp_out_of_range() {
    for tz in [None, Some("+02:00")] {
        let array = TimestampSecondArray::from(vec![i64::MAX]);
        let array: ArrayRef = match tz {
            Some(tz) => Arc::new(array.with_timezone(tz)),
            None => Arc::new(array),
        };
        let result = array.storage_array();
        assert!(result.is_err(), "{tz:?}: {result:?}");
    }
}
