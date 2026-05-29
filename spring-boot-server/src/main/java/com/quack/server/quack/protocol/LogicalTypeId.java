package com.quack.server.quack.protocol;

/**
 * DuckDB LogicalTypeId（与 Rust 端 u8 值对应）
 */
public enum LogicalTypeId {
    INVALID(0),
    BOOLEAN(1),
    TINYINT(2),
    SMALLINT(3),
    INTEGER(4),
    BIGINT(5),
    UTINYINT(6),
    USMALLINT(7),
    UINTEGER(8),
    UBIGINT(9),
    FLOAT(10),
    DOUBLE(11),
    TIMESTAMP(12),
    DATE(13),
    TIME(14),
    INTERVAL(15),
    HUGEINT(16),
    VARCHAR(17),
    BLOB(18),
    DECIMAL(19),
    TIMESTAMP_S(20),
    TIMESTAMP_MS(21),
    TIMESTAMP_NS(22),
    ENUM(23),
    LIST(24),
    STRUCT(25),
    MAP(26),
    JSON(101),
    UUID_TYPE(102);

    private final int value;

    LogicalTypeId(int value) {
        this.value = value;
    }

    public int getValue() {
        return value;
    }

    public static LogicalTypeId fromValue(int value) {
        for (LogicalTypeId type : values()) {
            if (type.value == value) {
                return type;
            }
        }
        return VARCHAR;
    }
}
