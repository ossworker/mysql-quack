package com.quack.server.quack;

import com.quack.server.quack.protocol.DataChunk;
import com.quack.server.quack.protocol.LogicalTypeId;
import com.quack.server.quack.protocol.QuackMessage;
import com.quack.server.quack.protocol.QuackMessageDecoder;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Service;

import java.sql.ResultSet;
import java.sql.ResultSetMetaData;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;

/**
 * Quack 协议核心处理器：消息路由 → SQL 执行 → 结果分批 → 编码响应
 */
@Service
public class QuackProtocolService {

    private static final int MAX_CHUNKS_PER_BATCH = 12;
    private static final long QUACK_VERSION = 1;

    private final QuackSessionManager sessionManager;

    @Value("${database.backend:duckdb}")
    private String databaseBackend;

    public QuackProtocolService(QuackSessionManager sessionManager) {
        this.sessionManager = sessionManager;
    }

    public QuackMessage handleMessage(byte[] requestBytes) {
        QuackMessage request;
        try {
            request = QuackMessageDecoder.decode(requestBytes);
        } catch (Exception e) {
            return new QuackMessage.ErrorResponse("Failed to decode message: " + e.getMessage());
        }
        return handleMessageInternal(request);
    }

    private QuackMessage handleMessageInternal(QuackMessage msg) {
        if (msg instanceof QuackMessage.ConnectionRequest) {
            return handleConnection((QuackMessage.ConnectionRequest) msg);
        } else if (msg instanceof QuackMessage.PrepareRequest) {
            return handlePrepare((QuackMessage.PrepareRequest) msg);
        } else if (msg instanceof QuackMessage.FetchRequest) {
            return handleFetch((QuackMessage.FetchRequest) msg);
        } else if (msg instanceof QuackMessage.AppendRequest) {
            return handleAppend((QuackMessage.AppendRequest) msg);
        } else if (msg instanceof QuackMessage.DisconnectMessage) {
            return handleDisconnect((QuackMessage.DisconnectMessage) msg);
        }
        return new QuackMessage.ErrorResponse("Unsupported message type: " + msg.type);
    }

    // ── CONNECTION_REQUEST ───────────────────────────────────
    private QuackMessage handleConnection(QuackMessage.ConnectionRequest req) {
        if (req.minVersion > QUACK_VERSION) {
            return new QuackMessage.ErrorResponse("Unsupported Quack version - server only supports version " + QUACK_VERSION);
        }
        if (!sessionManager.validateToken(req.authString)) {
            return new QuackMessage.ErrorResponse("Authentication failed");
        }
        try {
            QuackSession session = sessionManager.createSession();
            return new QuackMessage.ConnectionResponse(
                    session.sessionId,
                    "1.0.0",
                    System.getProperty("os.name"),
                    QUACK_VERSION
            );
        } catch (Exception e) {
            return new QuackMessage.ErrorResponse("Failed to create session: " + e.getMessage());
        }
    }

    // ── PREPARE_REQUEST ──────────────────────────────────────
    private QuackMessage handlePrepare(QuackMessage.PrepareRequest req) {
        QuackSession session = sessionManager.getSession(req.connectionId);
        if (session == null) {
            return new QuackMessage.ErrorResponse("Invalid connection id");
        }
        session.lastActivity = System.currentTimeMillis();
        synchronized (session) {
            try (Statement stmt = session.connection.createStatement()) {
                String sql = req.sqlQuery.trim();

                // MySQL 后端：拦截 DuckDB 专有的 catalog SQL，转换为 MySQL 兼容 SQL
                if (isMysqlBackend()) {
                    sql = rewriteCatalogSqlForMysql(sql);
                }

                // 判断是否为返回结果集的查询
                if (isQueryStatement(sql)) {
                    ResultSet rs = stmt.executeQuery(sql);
                    ResultSetConverter.Result result = ResultSetConverter.convert(rs);
                    rs.close();

                    List<DataChunk> allChunks = result.chunks();
                    List<DataChunk> firstBatch;
                    List<DataChunk> remaining;
                    if (allChunks.size() <= MAX_CHUNKS_PER_BATCH) {
                        firstBatch = allChunks;
                        remaining = List.of();
                    } else {
                        firstBatch = new ArrayList<>(allChunks.subList(0, MAX_CHUNKS_PER_BATCH));
                        remaining = new ArrayList<>(allChunks.subList(MAX_CHUNKS_PER_BATCH, allChunks.size()));
                    }
                    boolean needsMore = !remaining.isEmpty();

                    UUID uuid = UUID.randomUUID();
                    long hi = uuid.getMostSignificantBits();
                    long lo = uuid.getLeastSignificantBits();

                    if (needsMore) {
                        session.pendingResult = new QuackSession.PendingResult(remaining, result.colTypes(), result.colNames());
                    }

                    return new QuackMessage.PrepareResponse(
                            req.connectionId,
                            result.colTypes(),
                            result.colNames(),
                            needsMore,
                            firstBatch,
                            hi,
                            lo
                    );
                } else {
                    // DDL / DML / ATTACH 等不返回结果集的语句
                    stmt.execute(sql);
                    UUID uuid = UUID.randomUUID();
                    long hi = uuid.getMostSignificantBits();
                    long lo = uuid.getLeastSignificantBits();
                    return new QuackMessage.PrepareResponse(
                            req.connectionId,
                            List.of(),
                            List.of(),
                            false,
                            List.of(),
                            hi,
                            lo
                    );
                }
            } catch (SQLException e) {
                return new QuackMessage.ErrorResponse(e.getMessage());
            }
        }
    }

    /**
     * 判断 SQL 语句是否会返回结果集（SELECT / WITH / SHOW / DESCRIBE / EXPLAIN / PRAGMA / CALL / FROM）
     */
    private static boolean isQueryStatement(String sql) {
        String upper = sql.toUpperCase();
        return upper.startsWith("SELECT")
                || upper.startsWith("WITH")
                || upper.startsWith("SHOW")
                || upper.startsWith("DESCRIBE")
                || upper.startsWith("EXPLAIN")
                || upper.startsWith("PRAGMA")
                || upper.startsWith("CALL")
                || upper.startsWith("FROM");
    }

    private boolean isMysqlBackend() {
        return "mysql".equalsIgnoreCase(databaseBackend);
    }

    /**
     * 将 DuckDB 专有的 catalog SQL 重写为 MySQL 兼容 SQL。
     * quack client 在 ATTACH 时会发送 information_schema 及 duckdb_* 系统函数查询。
     */
    private static String rewriteCatalogSqlForMysql(String sql) {
        String upper = sql.toUpperCase();

        // 1. information_schema.schemata 查询 — 返回 catalog_name, schema_name
        if (upper.contains("INFORMATION_SCHEMA.SCHEMATA") && upper.contains("CATALOG_NAME")) {
            return "SELECT TABLE_CATALOG AS catalog_name, SCHEMA_NAME AS schema_name " +
                   "FROM information_schema.SCHEMATA " +
                   "WHERE SCHEMA_NAME NOT IN ('information_schema','mysql','performance_schema','sys') " +
                   "ORDER BY SCHEMA_NAME";
        }

        // 2. duckdb_tables() / duckdb_views() — 返回 schema_name, table_name, object_type
        if (upper.contains("DUCKDB_TABLES()") || upper.contains("DUCKDB_VIEWS()")) {
            return "SELECT TABLE_SCHEMA AS schema_name, TABLE_NAME AS table_name, " +
                   "CASE TABLE_TYPE WHEN 'BASE TABLE' THEN 'table' ELSE 'view' END AS object_type " +
                   "FROM information_schema.TABLES " +
                   "WHERE TABLE_SCHEMA NOT IN ('information_schema','mysql','performance_schema','sys') " +
                   "  AND TABLE_TYPE IN ('BASE TABLE','VIEW') " +
                   "ORDER BY TABLE_SCHEMA, TABLE_NAME";
        }

        // 3. information_schema.columns 查询 — 返回 table_schema, table_name, column_name, data_type
        if (upper.contains("INFORMATION_SCHEMA.COLUMNS") && upper.contains("TABLE_CATALOG")) {
            return "SELECT TABLE_SCHEMA AS table_schema, TABLE_NAME AS table_name, " +
                   "COLUMN_NAME AS column_name, DATA_TYPE AS data_type " +
                   "FROM information_schema.COLUMNS " +
                   "WHERE TABLE_SCHEMA NOT IN ('information_schema','mysql','performance_schema','sys') " +
                   "ORDER BY TABLE_SCHEMA, TABLE_NAME, ORDINAL_POSITION";
        }

        // 4. ORDER BY ALL 是 DuckDB 专有语法，MySQL 不支持，去除
        if (upper.contains("ORDER BY ALL")) {
            return sql.replaceAll("(?i)ORDER\\s+BY\\s+ALL", "");
        }

        return sql;
    }

    // ── FETCH_REQUEST ────────────────────────────────────────
    private QuackMessage handleFetch(QuackMessage.FetchRequest req) {
        QuackSession session = sessionManager.getSession(req.connectionId);
        if (session == null) {
            return new QuackMessage.ErrorResponse("Invalid connection id");
        }
        session.lastActivity = System.currentTimeMillis();
        synchronized (session) {
            QuackSession.PendingResult pending = session.pendingResult;
            if (pending == null || pending.remainingChunks.isEmpty()) {
                return new QuackMessage.FetchResponse(List.of(), null, List.of());
            }
            List<DataChunk> batch;
            if (pending.remainingChunks.size() <= MAX_CHUNKS_PER_BATCH) {
                batch = new ArrayList<>(pending.remainingChunks);
                session.pendingResult = null;
            } else {
                batch = new ArrayList<>(pending.remainingChunks.subList(0, MAX_CHUNKS_PER_BATCH));
                pending.remainingChunks = new ArrayList<>(pending.remainingChunks.subList(MAX_CHUNKS_PER_BATCH, pending.remainingChunks.size()));
            }
            return new QuackMessage.FetchResponse(batch, null, pending.colTypes);
        }
    }

    // ── APPEND_REQUEST ───────────────────────────────────────
    private QuackMessage handleAppend(QuackMessage.AppendRequest req) {
        QuackSession session = sessionManager.getSession(req.connectionId);
        if (session == null) {
            return new QuackMessage.ErrorResponse("Invalid connection id");
        }
        session.lastActivity = System.currentTimeMillis();
        synchronized (session) {
            try {
                DataChunk chunk;
                List<LogicalTypeId> colTypes;

                if (req.rawChunkBytes != null) {
                    // 先从数据库获取表的列类型信息，再解析 chunk
                    colTypes = getTableColumnTypes(session.connection, req.schemaName, req.tableName);
                    chunk = QuackMessageDecoder.decodeChunk(req.rawChunkBytes, colTypes);
                } else {
                    chunk = req.chunk;
                    colTypes = req.colTypes;
                }

                appendChunkToTable(session.connection, req.schemaName, req.tableName, chunk, colTypes);
                return new QuackMessage.SuccessResponse();
            } catch (SQLException e) {
                return new QuackMessage.ErrorResponse(e.getMessage());
            }
        }
    }

    // ── DISCONNECT_MESSAGE ───────────────────────────────────
    private QuackMessage handleDisconnect(QuackMessage.DisconnectMessage req) {
        if (sessionManager.removeSession(req.connectionId)) {
            return new QuackMessage.SuccessResponse();
        }
        return new QuackMessage.ErrorResponse("Connection does not exist / already disconnected");
    }

    // ── 辅助方法 ─────────────────────────────────────────────

    /**
     * 查询目标表的列类型，用于 AppendRequest chunk 解析
     */
    private List<LogicalTypeId> getTableColumnTypes(java.sql.Connection conn, String schema, String table)
            throws SQLException {
        String sql;
        if (schema != null && !schema.isEmpty()) {
            sql = "SELECT * FROM \"" + schema.replace("\"", "\"\"") + "\".\""
                    + table.replace("\"", "\"\"") + "\" WHERE 1=0";
        } else {
            sql = "SELECT * FROM \"" + table.replace("\"", "\"\"") + "\" WHERE 1=0";
        }
        try (Statement stmt = conn.createStatement();
             ResultSet rs = stmt.executeQuery(sql)) {
            ResultSetMetaData meta = rs.getMetaData();
            int colCount = meta.getColumnCount();
            List<LogicalTypeId> types = new ArrayList<>(colCount);
            for (int i = 1; i <= colCount; i++) {
                types.add(ResultSetConverter.mapJdbcType(meta.getColumnType(i), meta.getColumnTypeName(i)));
            }
            return types;
        }
    }

    private void appendChunkToTable(java.sql.Connection conn, String schema, String table,
                                    DataChunk chunk, List<LogicalTypeId> colTypes) throws SQLException {
        if (chunk.rowCount == 0) {
            return;
        }
        int colCount = colTypes.size();
        StringBuilder placeholders = new StringBuilder();
        for (int i = 0; i < colCount; i++) {
            if (i > 0) placeholders.append(", ");
            placeholders.append("?");
        }
        String sql;
        if (schema != null && !schema.isEmpty()) {
            sql = String.format("INSERT INTO \"%s\".\"%s\" VALUES (%s)", schema, table, placeholders);
        } else {
            sql = String.format("INSERT INTO \"%s\" VALUES (%s)", table, placeholders);
        }

        try (java.sql.PreparedStatement ps = conn.prepareStatement(sql)) {
            for (int row = 0; row < chunk.rowCount; row++) {
                for (int col = 0; col < colCount; col++) {
                    com.quack.server.quack.protocol.Value val = chunk.columns.get(col).get(row);
                    setParameter(ps, col + 1, val);
                }
                ps.addBatch();
            }
            ps.executeBatch();
        }
    }

    private void setParameter(java.sql.PreparedStatement ps, int index, com.quack.server.quack.protocol.Value val) throws SQLException {
        if (val instanceof com.quack.server.quack.protocol.Value.Null) {
            ps.setNull(index, java.sql.Types.NULL);
        } else if (val instanceof com.quack.server.quack.protocol.Value.BooleanValue v) {
            ps.setBoolean(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Int8 v) {
            ps.setByte(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Int16 v) {
            ps.setShort(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Int32 v) {
            ps.setInt(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Int64 v) {
            ps.setLong(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.UInt8 v) {
            ps.setShort(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.UInt16 v) {
            ps.setInt(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.UInt32 v) {
            ps.setLong(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.UInt64 v) {
            ps.setLong(index, v.value.longValue());
        } else if (val instanceof com.quack.server.quack.protocol.Value.Float32 v) {
            ps.setFloat(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Float64 v) {
            ps.setDouble(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Varchar v) {
            ps.setString(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Blob v) {
            ps.setBytes(index, v.value);
        } else if (val instanceof com.quack.server.quack.protocol.Value.Hugeint v) {
            ps.setLong(index, v.low);
        }
    }
}
