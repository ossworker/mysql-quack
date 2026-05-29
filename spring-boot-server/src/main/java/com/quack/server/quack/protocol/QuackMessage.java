package com.quack.server.quack.protocol;

import java.util.List;

/**
 * Quack 消息基类
 */
public sealed class QuackMessage {

    public final MessageType type;
    public final String connectionId;
    public final Long clientQueryId;

    protected QuackMessage(MessageType type, String connectionId, Long clientQueryId) {
        this.type = type;
        this.connectionId = connectionId != null ? connectionId : "";
        this.clientQueryId = clientQueryId;
    }

    // ── ConnectionRequest ──────────────────────────────────────
    public static final class ConnectionRequest extends QuackMessage {
        public final String authString;
        public final String clientDuckdbVersion;
        public final String clientPlatform;
        public final long minVersion;
        public final long maxVersion;

        public ConnectionRequest(String connectionId, String authString, String clientDuckdbVersion,
                                 String clientPlatform, long minVersion, long maxVersion) {
            super(MessageType.CONNECTION_REQUEST, connectionId, null);
            this.authString = authString;
            this.clientDuckdbVersion = clientDuckdbVersion;
            this.clientPlatform = clientPlatform;
            this.minVersion = minVersion;
            this.maxVersion = maxVersion;
        }
    }

    // ── ConnectionResponse ─────────────────────────────────────
    public static final class ConnectionResponse extends QuackMessage {
        public final String serverDuckdbVersion;
        public final String serverPlatform;
        public final long quackVersion;

        public ConnectionResponse(String connectionId, String serverDuckdbVersion, String serverPlatform,
                                  long quackVersion) {
            super(MessageType.CONNECTION_RESPONSE, connectionId, null);
            this.serverDuckdbVersion = serverDuckdbVersion;
            this.serverPlatform = serverPlatform;
            this.quackVersion = quackVersion;
        }
    }

    // ── PrepareRequest ────────────────────────────────────────
    public static final class PrepareRequest extends QuackMessage {
        public final String sqlQuery;

        public PrepareRequest(String connectionId, Long clientQueryId, String sqlQuery) {
            super(MessageType.PREPARE_REQUEST, connectionId, clientQueryId);
            this.sqlQuery = sqlQuery;
        }
    }

    // ── PrepareResponse ────────────────────────────────────────
    public static final class PrepareResponse extends QuackMessage {
        public final List<LogicalTypeId> resultTypes;
        public final List<String> resultNames;
        public final boolean needsMoreFetch;
        public final List<DataChunk> chunks;
        public final long resultUuidHigh;
        public final long resultUuidLow;

        public PrepareResponse(String connectionId, List<LogicalTypeId> resultTypes, List<String> resultNames,
                                 boolean needsMoreFetch, List<DataChunk> chunks, long resultUuidHigh, long resultUuidLow) {
            super(MessageType.PREPARE_RESPONSE, connectionId, null);
            this.resultTypes = resultTypes;
            this.resultNames = resultNames;
            this.needsMoreFetch = needsMoreFetch;
            this.chunks = chunks;
            this.resultUuidHigh = resultUuidHigh;
            this.resultUuidLow = resultUuidLow;
        }
    }

    // ── FetchRequest ──────────────────────────────────────────
    public static final class FetchRequest extends QuackMessage {
        public final long uuidHigh;
        public final long uuidLow;

        public FetchRequest(String connectionId, Long clientQueryId, long uuidHigh, long uuidLow) {
            super(MessageType.FETCH_REQUEST, connectionId, clientQueryId);
            this.uuidHigh = uuidHigh;
            this.uuidLow = uuidLow;
        }
    }

    // ── FetchResponse ─────────────────────────────────────────
    public static final class FetchResponse extends QuackMessage {
        public final List<DataChunk> chunks;
        public final Long batchIndex;
        public final List<LogicalTypeId> colTypes;

        public FetchResponse(List<DataChunk> chunks, Long batchIndex, List<LogicalTypeId> colTypes) {
            super(MessageType.FETCH_RESPONSE, "", null);
            this.chunks = chunks;
            this.batchIndex = batchIndex;
            this.colTypes = colTypes != null ? colTypes : List.of();
        }
    }

    // ── AppendRequest ─────────────────────────────────────────
    public static final class AppendRequest extends QuackMessage {
        public final String schemaName;
        public final String tableName;
        public final DataChunk chunk;
        public final List<LogicalTypeId> colTypes;
        /** 原始 chunk 字节（当 colTypes 未知时暂存，服务层查表后再解析） */
        public final byte[] rawChunkBytes;

        public AppendRequest(String connectionId, String schemaName, String tableName,
                               DataChunk chunk, List<LogicalTypeId> colTypes) {
            super(MessageType.APPEND_REQUEST, connectionId, null);
            this.schemaName = schemaName;
            this.tableName = tableName;
            this.chunk = chunk;
            this.colTypes = colTypes;
            this.rawChunkBytes = null;
        }

        public AppendRequest(String connectionId, String schemaName, String tableName, byte[] rawChunkBytes) {
            super(MessageType.APPEND_REQUEST, connectionId, null);
            this.schemaName = schemaName;
            this.tableName = tableName;
            this.chunk = new DataChunk();
            this.colTypes = List.of();
            this.rawChunkBytes = rawChunkBytes;
        }
    }

    // ── DisconnectMessage ─────────────────────────────────────
    public static final class DisconnectMessage extends QuackMessage {
        public DisconnectMessage(String connectionId) {
            super(MessageType.DISCONNECT_MESSAGE, connectionId, null);
        }
    }

    // ── SuccessResponse ───────────────────────────────────────
    public static final class SuccessResponse extends QuackMessage {
        public SuccessResponse() {
            super(MessageType.SUCCESS_RESPONSE, "", null);
        }
    }

    // ── ErrorResponse ─────────────────────────────────────────
    public static final class ErrorResponse extends QuackMessage {
        public final String message;

        public ErrorResponse(String message) {
            super(MessageType.ERROR_RESPONSE, "", null);
            this.message = message;
        }
    }
}
