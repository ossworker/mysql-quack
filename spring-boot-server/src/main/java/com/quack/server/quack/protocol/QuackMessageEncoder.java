package com.quack.server.quack.protocol;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.List;

/**
 * Quack 消息编码器（与 Rust message.rs 编码逻辑逐字节兼容）
 */
public final class QuackMessageEncoder {

    private QuackMessageEncoder() {}

    public static byte[] encode(QuackMessage msg) {
        byte[] headerPayload = encodeHeader(msg);
        byte[] bodyPayload = encodeBody(msg);
        byte[] headerBlock = block(headerPayload);
        byte[] bodyBlock = block(bodyPayload);
        byte[] result = new byte[headerBlock.length + bodyBlock.length];
        System.arraycopy(headerBlock, 0, result, 0, headerBlock.length);
        System.arraycopy(bodyBlock, 0, result, headerBlock.length, bodyBlock.length);
        return result;
    }

    private static byte[] block(byte[] payload) {
        byte[] result = new byte[4 + payload.length];
        ByteBuffer buf = ByteBuffer.wrap(result).order(ByteOrder.LITTLE_ENDIAN);
        buf.putInt(payload.length);
        buf.put(payload);
        return result;
    }

    private static byte[] encodeHeader(QuackMessage msg) {
        ByteBuffer buf = ByteBuffer.allocate(1024).order(ByteOrder.LITTLE_ENDIAN);
        // field 1: type (u8)
        BinaryUtils.writeFieldId(buf, 1);
        BinaryUtils.writeU8(buf, msg.type.getValue());
        // field 2: connection_id (string)
        BinaryUtils.writeFieldId(buf, 2);
        BinaryUtils.writeString(buf, msg.connectionId);
        // field 3: client_query_id (optional u64)
        BinaryUtils.writeFieldId(buf, 3);
        BinaryUtils.writeOptionalU64(buf, msg.clientQueryId);
        return trim(buf);
    }

    private static byte[] trim(ByteBuffer buf) {
        byte[] result = new byte[buf.position()];
        buf.flip();
        buf.get(result);
        return result;
    }

    private static byte[] encodeBody(QuackMessage msg) {
        ByteBuffer buf = ByteBuffer.allocate(65536).order(ByteOrder.LITTLE_ENDIAN);
        if (msg instanceof QuackMessage.ConnectionRequest) {
            encodeConnectionRequest(buf, (QuackMessage.ConnectionRequest) msg);
        } else if (msg instanceof QuackMessage.ConnectionResponse) {
            encodeConnectionResponse(buf, (QuackMessage.ConnectionResponse) msg);
        } else if (msg instanceof QuackMessage.PrepareRequest) {
            encodePrepareRequest(buf, (QuackMessage.PrepareRequest) msg);
        } else if (msg instanceof QuackMessage.PrepareResponse) {
            encodePrepareResponse(buf, (QuackMessage.PrepareResponse) msg);
        } else if (msg instanceof QuackMessage.FetchRequest) {
            encodeFetchRequest(buf, (QuackMessage.FetchRequest) msg);
        } else if (msg instanceof QuackMessage.FetchResponse) {
            encodeFetchResponse(buf, (QuackMessage.FetchResponse) msg);
        } else if (msg instanceof QuackMessage.AppendRequest) {
            encodeAppendRequest(buf, (QuackMessage.AppendRequest) msg);
        } else if (msg instanceof QuackMessage.DisconnectMessage) {
            // no body
        } else if (msg instanceof QuackMessage.SuccessResponse) {
            // no body
        } else if (msg instanceof QuackMessage.ErrorResponse) {
            encodeErrorResponse(buf, (QuackMessage.ErrorResponse) msg);
        }
        return trim(buf);
    }

    private static void encodeConnectionRequest(ByteBuffer buf, QuackMessage.ConnectionRequest m) {
        BinaryUtils.writeFieldId(buf, 1);
        BinaryUtils.writeString(buf, m.authString);
        BinaryUtils.writeFieldId(buf, 2);
        BinaryUtils.writeString(buf, m.clientDuckdbVersion);
        BinaryUtils.writeFieldId(buf, 3);
        BinaryUtils.writeString(buf, m.clientPlatform);
        BinaryUtils.writeFieldId(buf, 4);
        BinaryUtils.writeU64(buf, m.minVersion);
        BinaryUtils.writeFieldId(buf, 5);
        BinaryUtils.writeU64(buf, m.maxVersion);
    }

    private static void encodeConnectionResponse(ByteBuffer buf, QuackMessage.ConnectionResponse m) {
        BinaryUtils.writeFieldId(buf, 1);
        BinaryUtils.writeString(buf, m.serverDuckdbVersion);
        BinaryUtils.writeFieldId(buf, 2);
        BinaryUtils.writeString(buf, m.serverPlatform);
        BinaryUtils.writeFieldId(buf, 3);
        BinaryUtils.writeU64(buf, m.quackVersion);
    }

    private static void encodePrepareRequest(ByteBuffer buf, QuackMessage.PrepareRequest m) {
        BinaryUtils.writeFieldId(buf, 1);
        BinaryUtils.writeString(buf, m.sqlQuery);
    }

    private static void encodePrepareResponse(ByteBuffer buf, QuackMessage.PrepareResponse m) {
        BinaryUtils.writeFieldId(buf, 1);
        encodeTypeList(buf, m.resultTypes);
        BinaryUtils.writeFieldId(buf, 2);
        encodeStringList(buf, m.resultNames);
        BinaryUtils.writeFieldId(buf, 3);
        BinaryUtils.writeBool(buf, m.needsMoreFetch);
        BinaryUtils.writeFieldId(buf, 4);
        encodeChunkList(buf, m.chunks, m.resultTypes);
        BinaryUtils.writeFieldId(buf, 5);
        BinaryUtils.writeI64(buf, m.resultUuidHigh);
        BinaryUtils.writeU64(buf, m.resultUuidLow);
    }

    private static void encodeFetchRequest(ByteBuffer buf, QuackMessage.FetchRequest m) {
        BinaryUtils.writeFieldId(buf, 1);
        BinaryUtils.writeI64(buf, m.uuidHigh);
        BinaryUtils.writeU64(buf, m.uuidLow);
    }

    private static void encodeFetchResponse(ByteBuffer buf, QuackMessage.FetchResponse m) {
        BinaryUtils.writeFieldId(buf, 1);
        encodeChunkList(buf, m.chunks, m.colTypes);
        BinaryUtils.writeFieldId(buf, 2);
        BinaryUtils.writeOptionalU64(buf, m.batchIndex);
    }

    private static void encodeAppendRequest(ByteBuffer buf, QuackMessage.AppendRequest m) {
        BinaryUtils.writeFieldId(buf, 1);
        BinaryUtils.writeString(buf, m.schemaName);
        BinaryUtils.writeFieldId(buf, 2);
        BinaryUtils.writeString(buf, m.tableName);
        BinaryUtils.writeFieldId(buf, 3);
        byte[] chunkData = encodeChunk(m.chunk, m.colTypes);
        BinaryUtils.writeU32(buf, chunkData.length);
        buf.put(chunkData);
    }

    private static void encodeErrorResponse(ByteBuffer buf, QuackMessage.ErrorResponse m) {
        BinaryUtils.writeFieldId(buf, 1);
        BinaryUtils.writeString(buf, m.message);
    }

    // ── helpers ────────────────────────────────────────────────

    private static void encodeTypeList(ByteBuffer buf, List<LogicalTypeId> types) {
        BinaryUtils.writeU32(buf, types.size());
        for (LogicalTypeId t : types) {
            BinaryUtils.writeU8(buf, t.getValue());
        }
    }

    private static void encodeStringList(ByteBuffer buf, List<String> names) {
        BinaryUtils.writeU32(buf, names.size());
        for (String s : names) {
            BinaryUtils.writeString(buf, s);
        }
    }

    private static void encodeChunkList(ByteBuffer buf, List<DataChunk> chunks, List<LogicalTypeId> colTypes) {
        BinaryUtils.writeU32(buf, chunks.size());
        for (DataChunk chunk : chunks) {
            byte[] data = encodeChunk(chunk, colTypes);
            BinaryUtils.writeU32(buf, data.length);
            buf.put(data);
        }
    }

    private static byte[] encodeChunk(DataChunk chunk, List<LogicalTypeId> colTypes) {
        ByteBuffer buf = ByteBuffer.allocate(65536).order(ByteOrder.LITTLE_ENDIAN);
        BinaryUtils.writeU32(buf, chunk.rowCount);
        int colCount = chunk.columns.size();
        BinaryUtils.writeU32(buf, colCount);
        for (int colIdx = 0; colIdx < colCount; colIdx++) {
            List<Value> col = chunk.columns.get(colIdx);
            for (int row = 0; row < chunk.rowCount; row++) {
                Value val = col.get(row);
                encodeValue(buf, val);
            }
        }
        return trim(buf);
    }

    private static void encodeValue(ByteBuffer buf, Value val) {
        if (val instanceof Value.Null) {
            BinaryUtils.writeU8(buf, 0);
        } else if (val instanceof Value.BooleanValue v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeBool(buf, v.value);
        } else if (val instanceof Value.Int8 v) {
            BinaryUtils.writeU8(buf, 1);
            buf.put(v.value);
        } else if (val instanceof Value.Int16 v) {
            BinaryUtils.writeU8(buf, 1);
            buf.putShort(v.value);
        } else if (val instanceof Value.Int32 v) {
            BinaryUtils.writeU8(buf, 1);
            buf.putInt(v.value);
        } else if (val instanceof Value.Int64 v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeI64(buf, v.value);
        } else if (val instanceof Value.UInt8 v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeU8(buf, v.value);
        } else if (val instanceof Value.UInt16 v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeU16(buf, v.value);
        } else if (val instanceof Value.UInt32 v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeU32(buf, (int) v.value);
        } else if (val instanceof Value.UInt64 v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeU64(buf, v.value.longValue());
        } else if (val instanceof Value.Float32 v) {
            BinaryUtils.writeU8(buf, 1);
            buf.putFloat(v.value);
        } else if (val instanceof Value.Float64 v) {
            BinaryUtils.writeU8(buf, 1);
            buf.putDouble(v.value);
        } else if (val instanceof Value.Varchar v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeString(buf, v.value);
        } else if (val instanceof Value.Blob v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeU32(buf, v.value.length);
            buf.put(v.value);
        } else if (val instanceof Value.Hugeint v) {
            BinaryUtils.writeU8(buf, 1);
            BinaryUtils.writeI64(buf, v.high);
            BinaryUtils.writeU64(buf, v.low);
        }
    }
}
