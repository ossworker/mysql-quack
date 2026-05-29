package com.quack.server.quack;

import com.quack.server.quack.protocol.DataChunk;
import com.quack.server.quack.protocol.LogicalTypeId;

import java.sql.Connection;
import java.util.List;

/**
 * Quack 会话实体：每个会话持有独立的 JDBC Connection
 */
public class QuackSession {
    public final String sessionId;
    public final Connection connection;
    public volatile PendingResult pendingResult;
    public final long createdAt;
    public volatile long lastActivity;

    public QuackSession(String sessionId, Connection connection) {
        this.sessionId = sessionId;
        this.connection = connection;
        this.pendingResult = null;
        this.createdAt = System.currentTimeMillis();
        this.lastActivity = this.createdAt;
    }

    /**
     * 挂起的查询结果（用于流式分批 FETCH）
     */
    public static class PendingResult {
        public List<DataChunk> remainingChunks;
        public final List<LogicalTypeId> colTypes;
        public final List<String> colNames;

        public PendingResult(List<DataChunk> remainingChunks, List<LogicalTypeId> colTypes, List<String> colNames) {
            this.remainingChunks = remainingChunks;
            this.colTypes = colTypes;
            this.colNames = colNames;
        }
    }
}
