/// storage 子模块 — 对应 C++ storage/ 目录
/// 实现 ATTACH 'quack:...' AS remote 所需的 Catalog/Schema/Table 层
pub mod catalog;
pub mod schema;
pub mod table;
pub mod transaction;
