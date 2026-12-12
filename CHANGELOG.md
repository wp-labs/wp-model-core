# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.10.3] - 2026-12-12

### ⚠️ BREAKING CHANGES

- **`DateTimeValue` 由 `NaiveDateTime` 类型别名改为结构体**：`{ naive, offset: Option<FixedOffset> }`。
  带偏移的日志（CLF `+0800`、RFC 3339 `+08:00`、`Z`）保留来源声明的偏移，
  `to_utc()` / `unix_seconds()` / `unix_millis()` / `unix_micros()` 在偏移已知时给出唯一瞬间。
  修复 wp-labs/warp-parse#383：同一墙钟 `01:40:02 +0800` 与 `01:40:02 +0000`
  现在对应相差 8 小时的时间戳，不再被同一个 `zone` 解释成同一时刻。

### Added

- `DateTimeValue::{new, from_naive, with_offset, from_parts, naive, offset, is_anchored, to_utc, unix_seconds, unix_millis, unix_micros}`。
- `From<DateTime<FixedOffset>>`（保留偏移）与 `From<DateTime<Utc>>`（标记 `+00:00`）。

### Changed

- 展示与 serde 线格式仍然只输出墙钟，sink / 知识库输出与旧 JSON 保持一致（旧字符串仍可反序列化）。
- `Field::from_time` 第二参数放宽为 `impl Into<DateTimeValue>`，传 `NaiveDateTime` 的调用点无需修改；
  `DateTimeValue` 实现 `Deref<Target = NaiveDateTime>`，`.date()` / `.format()` 等调用保持可用。
- `PartialEq` / `Ord` 按 `(墙钟, 偏移)` 比较；需要按瞬间比较时用 `unix_*` / `to_utc`。

## [0.10.2]

### ⚠️ BREAKING CHANGES

- **`wp_event_id` 改为确定性布局 `秒(32) | 实例号(10) | 每秒计数器(22)`**。
  此前的 `next_wp_event_id()` 返回「随机 63 位种子 + 进程内计数器」，跨实例虽无结构关联，
  但同秒启动的多实例仍可能产生重叠区间，而且 ID 无法反解时间。现在：时间位于高位
  （`ORDER BY wp_event_id` 即时间序，覆盖到 2106-02-07），实例号居中，计数器每秒归零。
  旧 ID 与新 ID 混存不报错（`wp_event_id` 一直是字符串字段），但交界处不再有序。

### Added

- **`WP_INS_ID` 实例号**：取值 `100..=1123`（`INS_ID_BASE..=INS_ID_MAX`，1024 个实例），
  未设置时回退默认值 `100`。读取路径与 `WP_GLOBAL_TAGS` 完全一致 —— 进程环境优先，
  其次 work root 的 `.env` / `.warp_parse/.env`。
- **`init_instance_id_from_env()`**：启动期校验入口。非法值（非数字、越界、首次发号后被改动）
  返回错误，调用方应终止启动，避免多个实例静默共用同一个 lane。
- **`compose_event_id()` / `decompose_event_id()`**：按布局拼装/拆解（时间、实例号、计数器），
  便于下游反解与排查。
- 布局常量：`SECS_BITS` / `LANE_BITS` / `COUNTER_BITS` / `MAX_SECS` / `MAX_LANE` /
  `MAX_COUNTER` / `INS_ID_BASE` / `INS_ID_MAX` / `WP_INS_ID_ENV`。

### Changed

- **每秒计数器 4,194,304 条**：单实例压测 200 万 EPS 仍有 2.1 倍余量。超出时逻辑秒前进一格
  （不 stall、不回绕），保证进程内严格单调。
- **挂钟回拨保护**：取 `max(挂钟, 已用逻辑秒)`，回拨期间沿用逻辑秒继续累加计数器。
- **启动对齐**：首次发号的逻辑秒 = 「首次发号所在整秒 + 1」，使同秒异常重启不会重放上一轮
  用过的号。

### Fixed

- **多实例 `wp_event_id` 重复**：实例号互不相同的进程之间不再可能碰撞（时间位与计数器位
  完全隔离在各自 lane 内）。

## [0.10.1]

> 注：本版号是 patch，但**含破坏性变更**（见下，`DataType::Array` 载荷类型改变）。
> 严格按语义化版本应为 `0.11.0`；项目决定把未发布的 0.10.1 直接包含它，故保留 patch 号。

### ⚠️ BREAKING CHANGES

- **`DataType::Array` 的载荷类型 `String` → `ArraySubtype`**：子类型仍是自由字符串（不校验已知类型名，旧名 `digit` 照样收），但载荷私有、**四条构造路径全部规范化**（`ArraySubtype::new` / `From<&str>` / `From<String>` / serde 反序列化）：前后空白 trim，trim 后为空 → `"auto"`。因此 `Array("int ")` 与 `Array("int")` 不再可能同时存在（`DataType` 派生 `PartialEq`/`Eq`/`Hash`，此前两者不等、哈希不同，会让类型比对与类型映射**静默不匹配**）；wire 形态不变，但带空格的旧 wire 值读进来即被规范化。下游把 `DataType::Array(s.to_string())` 改为 `DataType::Array(s.to_string().into())`（或 `s.as_str().into()`）即可；只做 `match DataType::Array(_)` 的调用方不受影响。

### Changed

- **类型名解析容忍前后空白**：`from(" int ")` / `from(" array/int ")` / `to_arr(" array/int ")` 现在规范化到 `Int` / `Array("int")`；此前报 `unknown meta`。全空白仍报错（不静默给 `Auto`），大小写仍严格（`"Int"` / `"ARRAY/int"` 被拒）。子类型只规范化**前后**空白，**内部空白保留**（`"array/i nt"` → `Array("i nt")`）。

### Removed

- **删除 `src/model/compare.rs`**：死文件（未挂进模块树、`orion_exp` 非依赖、`match` 缺 `Value::BigUint` 分支），自 0.9.0 起就不参与编译；比较语义由外部 `orion_exp` 适配层提供。

### Fixed

- **README 的 license 与依赖列表与事实不符**：正文写 `Elastic License 2.0`（`LICENSE` / `Cargo.toml` / crates.io 元数据均为 Apache-2.0，0.8.4 起已切换）；依赖列表写 `ipnet`（既非依赖也无引用，`IpNetValue` 用 `std::net::IpAddr`），改列 `num-bigint`。
- **0.10.0 段对 `to_arr` 的描述不实**：`Array` 子类型是自由字符串，`to_arr("array/digit")` 并不改名。

### Tests

- 规范化作为**类型不变量**钉死：`Array("int ".into()) == Array("int".into())`、serde `{"array":"int "}` 读 → `Array("int")` 且写出为 `{"array":"int"}`、`ArraySubtype::new("")` / `new("  ")` → `"auto"`。
- 边界：`array /int`（`array` 与 `/` 之间空白）、Unicode 空白（NBSP / 表意空格 / 行分隔符被削、ZWSP 不削）、子类型仅空白 → `auto`、**内部空白刻意保留**、错误信息回显 trim 后的名字、`to_arr("")` / `to_arr("   ")` 的直接报错路径。

## [0.10.0]

### ⚠️ BREAKING CHANGES

- **`Value::Digit` → `Value::Int`**：整数变体正名为 `Int`，与 `Value::Float` 成对；类型别名 `DigitValue` → `IntValue`。穷尽 `match Value` 的调用方需改名
- **`Value` 的 serde wire 名随变体名改变**：`{"Digit":42}` → `{"Int":42}`（`Value` 是裸 `#[derive(Serialize)]`，本次**有意不加**兼容别名）；`Value::tag()` 由 `"Digit"` 改为 `"Int"`
- **`DataType::Digit` → `DataType::Int`**：serde 名 `"digit"` → `"int"`，常量 `DIGIT` → `INT`，`DataType::from("digit")` / `static_name()` / `Display` 一并改为 `int`。**`Array` 子类型不受影响**（自由字符串，不做已知类型名校验/改名：`to_arr("array/digit")` 仍得 `Array("digit")`）。穷尽 `match DataType` 的调用方需改名
- **公开构造器 `from_digit` → `from_int`**（`Field` / `RecordItemFactory` / `Record` / `FieldStorage`）

### Changed

- 文档与示例同步到新名（`README.md`、`docs/{zh,en}/wp-model-core.md`、`src/model/README.md`）

### Tests

- 锁定新的 wire 名与解析契约：`Value::Int` ↔ `{"Int":42}`（旧 `{"Digit":…}` 被拒）、`DataType::Int` ↔ `"int"`、`from("int")` 与 `from("bigint")` 不混淆、旧名 `"digit"` 被拒、`i64` 极值往返精确

## [0.9.0]

### ⚠️ BREAKING CHANGES

- **`Value` enum 新增 `BigUint` 变体**：`Value::BigUint(num_bigint::BigUint)` 任意精度无符号整数；穷尽 `match Value` 的调用方需补充该分支
- **`DataType` enum 新增 `BigInt` 变体**（serde `"bigint"`），作为 `Value::BigUint` 字段的元类型；穷尽 `match DataType` 的调用方需补充该分支

### Added

#### Arbitrary-Precision Integer (`Value::BigUint`)

- `Value::BigUint(num_bigint::BigUint)` 变体——任意精度无符号整数，无精度损失；用于 IPv4/IPv6 统一数值键等超出 `i64` 范围的整数场景
- `From<BigUint> for Value` 实现
- `Display` 输出纯十进制字符串
- `tag()` 返回 `"BigUint"`；`is_empty()` 恒为 `false`
- **serde 自定义序列化**：以十进制字符串形式（`{"BigUint":"134744072"}`），避免 `num-bigint` 默认内部 limbs 数组格式（跨语言不友好、暴露内部结构），且避免超出 JSON number 精度；反序列化接受十进制字符串

#### BigInt DataType

- `DataType::BigInt` 变体（serde rename `"bigint"`），作为 `Value::BigUint` 字段的元类型
- `BIGINT` 常量（`"bigint"`）
- `DataType::from("bigint")` / `static_name()` 支持

### Dependencies

- Add `num-bigint = "0.4"`（feature `serde`）

### Migration Guide

穷尽 `match Value` / `match DataType` 的调用方需为新增变体补充分支：

- `Value::BigUint(v)` → 通常以 `v.to_string()` 输出十进制字符串，或按 `BigUint` 语义处理（比较/区间运算）
- `DataType::BigInt` → 可映射为字符串/任意精度数字列（如 PostgreSQL `numeric`），格式化输出十进制字符串

## [0.8.6]

### Added

#### Event ID Generator

- New public `event_id` module exposing `next_wp_event_id()` for generating process-local monotonically increasing `wp_event_id` values
- Seed initialization now mixes wall-clock time, process ID, and runtime entropy so restarts do not fall back to a fixed starting value
- Unit tests cover monotonic generation within one process plus non-zero and variable seed composition when wall-clock time is unavailable

### Changed

- Align release automation with the library version admin flow in `_gal/adm.gxl`

## [0.8.5]

### Added

#### RawData Container

- New `raw` module with `RawData` enum — a unified raw data representation supporting multiple underlying storage backends
  - `RawData::String(String)` — UTF-8 string storage
  - `RawData::Bytes(Bytes)` — `bytes::Bytes` ref-counted storage, suitable for network I/O scenarios
  - `RawData::ArcBytes(Arc<Vec<u8>>)` — `Arc` shared byte storage, enables zero-copy sharing
- Constructors: `from_string()`, `from_arc_bytes()`, `from_arc_slice()` (compatibility shim for legacy `Arc<[u8]>`, incurs one extra copy)
- Data access: `as_bytes()` — unified `&[u8]` accessor, zero-copy
- Conversion: `to_bytes()` — convert to `Bytes` (copies when necessary); `into_bytes()` — consume self into `Bytes` (reuses buffer when possible)
- Utility methods: `len()`, `is_empty()`, `is_zero_copy()`
- Trait implementations: `Debug`, `Clone`, `Display` (lossy UTF-8 conversion for non-UTF-8 data)

### Dependencies

- Add `bytes = "1"` dependency

## [0.8.4]

### ⚠️ BREAKING CHANGES

- **`DataRecord` type change**: `Record<Field<Value>>` → `Record<FieldStorage>`, supports mixed Arc-shared and owned storage
- **`Value::Array` type change**: `Vec<Field<Value>>` → `Vec<FieldStorage>`, migrate with `.into_iter().collect()`
- **`ObjectValue` internal storage change**: `BTreeMap<SmolStr, Field<Value>>` → `BTreeMap<SmolStr, FieldStorage>`, auto-converts via `From` trait
- **`FieldStorage` restructured**: enum → struct + `ValueStorage` enum; `FieldStorage::Owned(field)` / `FieldStorage::Shared(arc)` no longer valid, use `from_owned()` / `from_shared()` instead
- **`FieldStorage::from_shared()` signature change**: `from_shared(Field<Value>)` → `from_shared(Arc<Field<Value>>)`, caller controls Arc creation
- **`get_field(usize)` renamed to `field_at(usize)`**, `get_field` now looks up by name
- **`DataRecord::get_field()` return type change**: `Option<&Field<Value>>` → `Option<FieldRef<'_>>`, provides cur_name-aware zero-copy access
- **License**: Elastic-2.0 → Apache-2.0

### Added

#### FieldStorage — Mixed Ownership Storage

- `FieldStorage` struct — field storage supporting zero-copy sharing and exclusive ownership
  - `ValueStorage::Shared(Arc<Field<Value>>)` — Arc-shared, clone only increments ref count (~5ns)
  - `ValueStorage::Owned(Field<Value>)` — exclusive ownership
- Core methods: `from_shared()`, `from_owned()`, `as_field()`, `as_field_mut()` (clone-on-write), `into_owned()`, `is_shared()`, `is_owned()`, `shared_count()`
- Trait implementations: `RecordItem`, `RecordItemFactory`, `LevelFormatAble`, `Display`, `PartialEq`, `Eq`, `Serialize`, `Deserialize`

#### Zero-Copy set_name

- `set_name(impl Into<FNameStr>)` — only modifies the `cur_name` overlay, does not clone the underlying `DataField`
- `get_name()` — priority: `cur_name` > `field.name`
- `get_value()` / `get_meta()` — convenience accessors
- `cur_name` type is `FNameStr` (SmolStr), inline storage for ≤22 bytes, zero heap allocation

#### FieldRef — Zero-Copy Field Reference

- `FieldRef<'a>` — 8-byte zero-allocation wrapper providing a cur_name-aware consistent view
  - `get_name()` / `get_meta()` / `get_value()` — zero-copy access, returns `'a` lifetime references
  - `to_owned()` — lazily clones and applies cur_name
  - `has_name_override()` / `is_shared()` / `shared_count()`
  - Traits: `Debug`, `Display`, `PartialEq<Field<Value>>`, `PartialEq<FieldRef>`, `Copy`, `Clone`
- `FieldStorage::field_ref()` — obtain a `FieldRef`
- `DataRecord::get_field()` — returns `Option<FieldRef<'_>>` (cur_name-aware)
- `DataRecord::get_field_owned()` — get an owned field with cur_name applied
- `DataRecord::field_refs()` — cur_name-aware field iterator

#### Record API

- `push_shared()`, `push_owned()` — add fields by storage type
- `field_at(usize)` — access by index
- `get_field(name)`, `get_field_mut(name)` — lookup by name
- `fields()`, `fields_mut()` — field iterators (Shared variant uses clone-on-write)
- `storage_stats()` — report Shared/Owned counts
- `into_owned_record()` — convert to `Record<Field<Value>>`
- `append(impl Into<T>)`, `push()` — generic append
- `len()`, `is_empty()` — utility methods

#### Type Conversions

- `From<Field<Value>>`, `From<Arc<Field<Value>>>` → `FieldStorage`
- `From<Vec<DataField>>`, `From<DataField>` → `DataRecord`
- `FromIterator<Field<Value>>` → `Vec<FieldStorage>`
- `From<BTreeMap<SmolStr, DataField>>` → `ObjectValue`
- `ObjectValue::insert()` accepts `impl Into<FieldStorage>`
- `Field` type re-exported from `wp_model_core::model`

### Performance Improvements

- Shared field clone: 50–500ns → ~5ns (Arc ref count increment)
- Zero-copy rename: `set_name()` does not trigger `Arc<DataField>` clone
- Multi-stage pipelines: 2–3x performance improvement, multiple stages share the same Arc with independent naming
- Memory footprint: ~70% reduction by avoiding redundant clones of large field values

### Migration Guide

```rust
// Basic usage — no changes required
let mut record = DataRecord::default();

// Mixed storage + zero-copy rename
let field = Arc::new(Field::new(DataType::Chars, "HOST", Value::from("192.168.1.1")));
record.push_shared(Arc::clone(&field));

let mut storage = FieldStorage::from_shared(Arc::clone(&field));
storage.set_name("server_ip");  // zero-copy!

// Dynamic fields
record.push_owned(Field::new(DataType::Digit, "count", Value::from(42)));
record.append(FieldStorage::from_digit("age", 30));

// Value::Array migration
let arr = Value::Array(vec![field1, field2].into_iter().collect());

// ObjectValue
obj.insert("key".into(), field.into());

// Convert to fully owned
let owned_record = record.into_owned_record();
```

## [0.7.2] - 2026-02-07

### Added

- Add `id: u64` field to `Record<T>` struct for direct access to record ID
- Update `set_id()` method to set both the new `id` field and maintain backward compatibility by storing ID in items collection as `wp_event_id`

## [0.7.1] - 2026-01-16

### Added

- Add `KvArr` variant to `DataType` enum for key-value array type support
- Add `KVARR` constant with value `"kvarr"`
- Add serde serialization support for `KvArr` with rename `"kvarr"`

## [0.7.0] - 2026-01-15

### Added

- Initial release of wp-model-core
- `DataType` enum with comprehensive type definitions (Bool, Chars, Symbol, Digit, Float, Time variants, IP, Domain, Email, etc.)
- `Value`, `Field`, and `Record` primitives for the Warp PASE stack
- Serde serialization/deserialization support
- Time format aliases (CLF, RFC3339, RFC2822, timestamp)
- HTTP type support (request, status, agent, method)
- Array type with subtype specification

[Unreleased]: https://github.com/wp-labs/wp-model-core/compare/v0.10.1...HEAD
[0.10.1]: https://github.com/wp-labs/wp-model-core/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/wp-labs/wp-model-core/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/wp-labs/wp-model-core/compare/v0.8.9...v0.9.0
[0.8.6]: https://github.com/wp-labs/wp-model-core/compare/v0.8.5...v0.8.6
[0.8.5]: https://github.com/wp-labs/wp-model-core/compare/v0.8.4...v0.8.5
[0.8.4]: https://github.com/wp-labs/wp-model-core/compare/v0.8.3...v0.8.4
[0.8.3]: https://github.com/wp-labs/wp-model-core/compare/v0.7.2...v0.8.3
[0.7.2]: https://github.com/wp-labs/wp-model-core/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/wp-labs/wp-model-core/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/wp-labs/wp-model-core/releases/tag/v0.7.0
