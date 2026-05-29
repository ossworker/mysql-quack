package com.quack.server.quack;

import com.quack.server.quack.protocol.DataChunk;
import com.quack.server.quack.protocol.LogicalTypeId;
import com.quack.server.quack.protocol.Value;

import java.math.BigDecimal;
import java.sql.*;
import java.util.ArrayList;
import java.util.List;

/**
 * JDBC ResultSet → DataChunk 高性能转换器（列式、无中间对象）
 */
public final class ResultSetConverter {

    private ResultSetConverter() {}

    public static final int CHUNK_SIZE = 2048;
    public static final int MAX_CHUNKS_PER_BATCH = 12;

    public static Result convert(ResultSet rs) throws SQLException {
        ResultSetMetaData meta = rs.getMetaData();
        int colCount = meta.getColumnCount();

        List<String> colNames = new ArrayList<>(colCount);
        List<LogicalTypeId> colTypes = new ArrayList<>(colCount);
        for (int i = 1; i <= colCount; i++) {
            colNames.add(meta.getColumnLabel(i));
            colTypes.add(mapJdbcType(meta.getColumnType(i), meta.getColumnTypeName(i)));
        }

        List<DataChunk> chunks = new ArrayList<>();
        DataChunk current = new DataChunk(colCount);

        while (rs.next()) {
            for (int col = 0; col < colCount; col++) {
                current.columns.get(col).add(convertValue(rs, col + 1, colTypes.get(col)));
            }
            current.rowCount++;
            if (current.rowCount >= CHUNK_SIZE) {
                chunks.add(current);
                current = new DataChunk(colCount);
            }
        }
        if (current.rowCount > 0) {
            chunks.add(current);
        }

        return new Result(colTypes, colNames, chunks);
    }

    private static Value convertValue(ResultSet rs, int colIndex, LogicalTypeId type) throws SQLException {
        try {
            return switch (type) {
                case BOOLEAN -> new Value.BooleanValue(rs.getBoolean(colIndex));
                case TINYINT -> new Value.Int8(rs.getByte(colIndex));
                case SMALLINT -> new Value.Int16(rs.getShort(colIndex));
                case INTEGER -> new Value.Int32(rs.getInt(colIndex));
                case BIGINT, TIMESTAMP, DATE, TIME -> new Value.Int64(rs.getLong(colIndex));
                case UTINYINT -> new Value.UInt8((short) (rs.getByte(colIndex) & 0xFF));
                case USMALLINT -> new Value.UInt16(rs.getShort(colIndex) & 0xFFFF);
                case UINTEGER -> new Value.UInt32(rs.getInt(colIndex) & 0xFFFFFFFFL);
                case UBIGINT -> new Value.UInt64(BigDecimal.valueOf(rs.getLong(colIndex)).toBigInteger());
                case FLOAT -> new Value.Float32(rs.getFloat(colIndex));
                case DOUBLE -> new Value.Float64(rs.getDouble(colIndex));
                case BLOB -> {
                    byte[] bytes = rs.getBytes(colIndex);
                    yield new Value.Blob(bytes != null ? bytes : new byte[0]);
                }
                case HUGEINT, UUID_TYPE -> {
                    long val = rs.getLong(colIndex);
                    yield new Value.Hugeint(0, val);
                }
                default -> {
                    String s = rs.getString(colIndex);
                    yield s != null ? new Value.Varchar(s) : (Value) Value.Null.INSTANCE;
                }
            };
        } catch (SQLException e) {
            String s = rs.getString(colIndex);
            return s != null ? new Value.Varchar(s) : (Value) Value.Null.INSTANCE;
        }
    }

    public static LogicalTypeId mapJdbcType(int sqlType, String typeName) {
        // 优先根据类型名称（DuckDB 返回的精确类型）判断
        if (typeName != null) {
            String upper = typeName.toUpperCase();
            switch (upper) {
                case "UTINYINT": return LogicalTypeId.UTINYINT;
                case "USMALLINT": return LogicalTypeId.USMALLINT;
                case "UINTEGER": return LogicalTypeId.UINTEGER;
                case "UBIGINT": return LogicalTypeId.UBIGINT;
                case "HUGEINT": return LogicalTypeId.HUGEINT;
                case "UUID": return LogicalTypeId.UUID_TYPE;
                case "JSON": return LogicalTypeId.JSON;
                case "TINYINT": return LogicalTypeId.TINYINT;
                case "SMALLINT": return LogicalTypeId.SMALLINT;
                case "INTEGER", "INT": return LogicalTypeId.INTEGER;
                case "BIGINT": return LogicalTypeId.BIGINT;
                case "FLOAT": return LogicalTypeId.FLOAT;
                case "DOUBLE": return LogicalTypeId.DOUBLE;
                case "BOOLEAN", "BOOL": return LogicalTypeId.BOOLEAN;
                case "BLOB": return LogicalTypeId.BLOB;
                case "TIMESTAMP", "TIMESTAMP WITH TIME ZONE": return LogicalTypeId.TIMESTAMP;
                case "DATE": return LogicalTypeId.DATE;
                case "TIME": return LogicalTypeId.TIME;
                case "VARCHAR", "TEXT", "STRING": return LogicalTypeId.VARCHAR;
                case "DECIMAL", "NUMERIC": return LogicalTypeId.DECIMAL;
                default: break;
            }
        }
        return mapJdbcType(sqlType);
    }

    private static LogicalTypeId mapJdbcType(int sqlType) {
        return switch (sqlType) {
            case java.sql.Types.BOOLEAN -> LogicalTypeId.BOOLEAN;
            case java.sql.Types.TINYINT -> LogicalTypeId.TINYINT;
            case java.sql.Types.SMALLINT -> LogicalTypeId.SMALLINT;
            case java.sql.Types.INTEGER -> LogicalTypeId.INTEGER;
            case java.sql.Types.BIGINT -> LogicalTypeId.BIGINT;
            case java.sql.Types.FLOAT -> LogicalTypeId.FLOAT;
            case java.sql.Types.DOUBLE, java.sql.Types.REAL -> LogicalTypeId.DOUBLE;
            case java.sql.Types.DECIMAL, java.sql.Types.NUMERIC -> LogicalTypeId.DECIMAL;
            case java.sql.Types.VARCHAR, java.sql.Types.CHAR, java.sql.Types.NVARCHAR,
                 java.sql.Types.LONGVARCHAR -> LogicalTypeId.VARCHAR;
            case java.sql.Types.BINARY, java.sql.Types.VARBINARY, java.sql.Types.BLOB,
                 java.sql.Types.LONGVARBINARY -> LogicalTypeId.BLOB;
            case java.sql.Types.TIMESTAMP -> LogicalTypeId.TIMESTAMP;
            case java.sql.Types.DATE -> LogicalTypeId.DATE;
            case java.sql.Types.TIME -> LogicalTypeId.TIME;
            default -> LogicalTypeId.VARCHAR;
        };
    }

    public static record Result(List<LogicalTypeId> colTypes, List<String> colNames, List<DataChunk> chunks) {}
}
