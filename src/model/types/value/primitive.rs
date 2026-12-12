use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::ops::Deref;

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(PartialEq, Serialize, Deserialize, Debug, Clone, Eq)]
pub struct HexT(pub u128);

impl Display for HexT {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#X}", self.0)
    }
}
pub type IntValue = i64;
pub type FloatValue = f64;

/// 带可选偏移的墙钟时间。
///
/// - `naive` 是数据里写下的墙钟读数，展示与序列化都以它为准；
/// - `offset` 是数据源自己声明的偏移（CLF/RFC3339 的 `±HH:MM`、`Z`）。
///   `Some` 表示这个瞬间已由数据钉死，`None` 表示来源没有声明，
///   换算时间戳时需要调用方补一个偏移。
#[derive(PartialEq, Eq, Hash, Clone, Copy, Debug)]
pub struct DateTimeValue {
    naive: NaiveDateTime,
    offset: Option<FixedOffset>,
}

impl DateTimeValue {
    /// 等价于 `NaiveDateTime::new`：只有墙钟，没有偏移。
    pub const fn new(date: NaiveDate, time: NaiveTime) -> Self {
        Self {
            naive: NaiveDateTime::new(date, time),
            offset: None,
        }
    }

    /// 只有墙钟，没有偏移（来源未声明时区）。
    pub const fn from_naive(naive: NaiveDateTime) -> Self {
        Self {
            naive,
            offset: None,
        }
    }

    /// 墙钟 + 已知偏移。
    pub const fn with_offset(naive: NaiveDateTime, offset: FixedOffset) -> Self {
        Self {
            naive,
            offset: Some(offset),
        }
    }

    /// 墙钟 + 可选偏移。
    pub const fn from_parts(naive: NaiveDateTime, offset: Option<FixedOffset>) -> Self {
        Self { naive, offset }
    }

    /// 原始墙钟读数。
    pub const fn naive(&self) -> NaiveDateTime {
        self.naive
    }

    /// 数据源声明的偏移；`None` 表示来源未声明。
    pub const fn offset(&self) -> Option<FixedOffset> {
        self.offset
    }

    /// 能否唯一确定瞬间（即是否带偏移）。
    pub const fn is_anchored(&self) -> bool {
        self.offset.is_some()
    }

    /// 换算为 UTC；偏移未知时返回 `None`。
    pub fn to_utc(&self) -> Option<DateTime<Utc>> {
        let offset = self.offset?;
        let local = offset.from_local_datetime(&self.naive).single()?;
        Some(local.with_timezone(&Utc))
    }

    /// Unix 秒；偏移未知时返回 `None`。
    pub fn unix_seconds(&self) -> Option<i64> {
        self.to_utc().map(|dt| dt.timestamp())
    }

    /// Unix 毫秒；偏移未知时返回 `None`。
    pub fn unix_millis(&self) -> Option<i64> {
        self.to_utc().map(|dt| dt.timestamp_millis())
    }

    /// Unix 微秒；偏移未知时返回 `None`。
    pub fn unix_micros(&self) -> Option<i64> {
        self.to_utc().map(|dt| dt.timestamp_micros())
    }
}

impl From<NaiveDateTime> for DateTimeValue {
    fn from(value: NaiveDateTime) -> Self {
        Self::from_naive(value)
    }
}

impl From<DateTime<FixedOffset>> for DateTimeValue {
    fn from(value: DateTime<FixedOffset>) -> Self {
        Self::with_offset(value.naive_local(), *value.offset())
    }
}

impl From<DateTime<Utc>> for DateTimeValue {
    fn from(value: DateTime<Utc>) -> Self {
        Self::with_offset(
            value.naive_utc(),
            FixedOffset::east_opt(0).expect("UTC offset is always valid"),
        )
    }
}

impl Deref for DateTimeValue {
    type Target = NaiveDateTime;

    fn deref(&self) -> &Self::Target {
        &self.naive
    }
}

impl Display for DateTimeValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.naive)
    }
}

impl PartialOrd for DateTimeValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DateTimeValue {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.naive, self.offset.map(|o| o.local_minus_utc()))
            .cmp(&(other.naive, other.offset.map(|o| o.local_minus_utc())))
    }
}

/// 线格式与 `NaiveDateTime` 保持一致：只输出墙钟，偏移不进 JSON。
impl Serialize for DateTimeValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.naive.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for DateTimeValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NaiveDateTime::deserialize(deserializer).map(Self::from_naive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 27)
            .unwrap()
            .and_hms_opt(14, 4, 0)
            .unwrap()
    }

    #[test]
    fn naive_value_has_no_offset() {
        let value = DateTimeValue::from_naive(naive());
        assert_eq!(value.offset(), None);
        assert!(!value.is_anchored());
        assert_eq!(value.unix_millis(), None);
    }

    #[test]
    fn offset_value_pins_the_instant() {
        let east8 = FixedOffset::east_opt(8 * 3600).unwrap();
        let value = DateTimeValue::with_offset(naive(), east8);
        assert_eq!(value.offset(), Some(east8));
        assert!(value.is_anchored());
        // 14:04+08:00 == 06:04Z
        assert_eq!(value.unix_millis(), Some(1_795_759_440_000));
    }

    #[test]
    fn same_wall_clock_with_different_offsets_differs_by_offset() {
        let east8 = DateTimeValue::with_offset(naive(), FixedOffset::east_opt(8 * 3600).unwrap());
        let utc = DateTimeValue::with_offset(naive(), FixedOffset::east_opt(0).unwrap());
        assert_eq!(
            east8.unix_millis().unwrap() + 8 * 3600 * 1000,
            utc.unix_millis().unwrap()
        );
        // 编码不同即不相等，按瞬间比较请用 unix_* / to_utc
        assert_ne!(east8, utc);
    }

    #[test]
    fn from_fixed_offset_keeps_offset() {
        let dt: DateTime<FixedOffset> = FixedOffset::east_opt(8 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 11, 27, 14, 4, 0)
            .unwrap();
        let value = DateTimeValue::from(dt);
        assert_eq!(value.naive(), naive());
        assert_eq!(
            value.offset(),
            Some(FixedOffset::east_opt(8 * 3600).unwrap())
        );
    }

    #[test]
    fn from_utc_marks_zero_offset() {
        let dt = DateTime::<Utc>::from_timestamp_millis(1_795_759_440_000).unwrap();
        let value = DateTimeValue::from(dt);
        assert_eq!(value.offset(), Some(FixedOffset::east_opt(0).unwrap()));
        assert_eq!(value.unix_millis(), Some(1_795_759_440_000));
    }

    #[test]
    fn display_and_serde_stay_naive() {
        let east8 = DateTimeValue::with_offset(naive(), FixedOffset::east_opt(8 * 3600).unwrap());
        assert_eq!(east8.to_string(), "2026-11-27 14:04:00");
        let json = serde_json::to_string(&east8).unwrap();
        assert_eq!(json, "\"2026-11-27T14:04:00\"");
        let back: DateTimeValue = serde_json::from_str(&json).unwrap();
        assert_eq!(back.naive(), naive());
        assert_eq!(back.offset(), None);
    }

    #[test]
    fn ordering_is_by_wall_clock_then_offset() {
        let utc = DateTimeValue::with_offset(naive(), FixedOffset::east_opt(0).unwrap());
        let east8 = DateTimeValue::with_offset(naive(), FixedOffset::east_opt(8 * 3600).unwrap());
        assert!(utc < east8);
        assert!(DateTimeValue::from_naive(naive()) < utc);
    }

    #[test]
    fn value_time_wire_shape_is_pinned() {
        use crate::model::Value;

        // sink / 知识库依赖这个形状：枚举标签 + 纯墙钟字符串，偏移不上线
        let value = Value::Time(DateTimeValue::with_offset(
            naive(),
            FixedOffset::east_opt(8 * 3600).unwrap(),
        ));
        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(json, r#"{"Time":"2026-11-27T14:04:00"}"#);

        let back: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Value::Time(DateTimeValue::from_naive(naive())));
    }

    #[test]
    fn hash_is_consistent_with_equality() {
        use std::collections::HashSet;

        let mut set = HashSet::new();
        set.insert(DateTimeValue::from_naive(naive()));
        assert!(set.contains(&DateTimeValue::from_naive(naive())));
        assert!(!set.contains(&DateTimeValue::with_offset(
            naive(),
            FixedOffset::east_opt(0).unwrap()
        )));
    }

    #[test]
    fn new_mirrors_naive_datetime_new() {
        let date = NaiveDate::from_ymd_opt(2023, 10, 1).unwrap();
        let time = NaiveTime::from_hms_opt(10, 10, 0).unwrap();
        let value = DateTimeValue::new(date, time);
        assert_eq!(value.naive(), NaiveDateTime::new(date, time));
        assert!(!value.is_anchored());
    }

    #[test]
    fn negative_offset_crosses_the_day_boundary() {
        // 2026-11-27 01:30 -05:00 == 2026-11-27T06:30Z
        let west5 = DateTimeValue::with_offset(
            NaiveDate::from_ymd_opt(2026, 11, 27)
                .unwrap()
                .and_hms_opt(1, 30, 0)
                .unwrap(),
            FixedOffset::east_opt(-5 * 3600).unwrap(),
        );
        assert_eq!(west5.unix_seconds(), Some(1_795_761_000));
        assert_eq!(
            west5.to_utc().unwrap().naive_utc(),
            NaiveDate::from_ymd_opt(2026, 11, 27)
                .unwrap()
                .and_hms_opt(6, 30, 0)
                .unwrap()
        );
    }
}
