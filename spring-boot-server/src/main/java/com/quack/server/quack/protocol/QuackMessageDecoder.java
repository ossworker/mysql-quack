package com.quack.server.quack.protocol;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayList;
import java.util.List;

/**
 * Quack 消息解码器（与 Rust message.rs 解码逻辑逐字节兼容）
 */
public final class QuackMessageDecoder {

    private QuackMessageDecoder() {}

    public static QuackMessage decode(byte[] data) {
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        byte[] headerPayload = readBlock(buf);
        byte[] bodyPayload = readBlock(buf);

        ByteBuffer header = ByteBuffer.wrap(headerPayload).order(ByteOrder.LITTLE_ENDIAN);
        ByteBuffer body = ByteBuffer.wrap(bodyPayload).order(ByteOrder.LITTLE_ENDIAN);

        int msgType = -1;
        String connectionId = "";
        Long clientQueryId = null;

        while (header.hasRemaining()) {
            int fieldId = BinaryUtils.readU32(header);
            switch (fieldId) {
                case 1 -> msgType = BinaryUtils.readU8(header);
                case 2 -> connectionId = BinaryUtils.readString(header);
                case 3 -> clientQueryId = BinaryUtils.readOptionalU64(header);
            }
        }

        MessageType type = MessageType.fromValue(msgType);
        return decodeBody(body, type, connectionId, clientQueryId);
    }

    private static byte[] readBlock(ByteBuffer buf) {
        int len = BinaryUtils.readU32(buf);
        byte[] data = new byte[len];
        buf.get(data);
        return data;
    }

    private static QuackMessage decodeBody(ByteBuffer buf, MessageType type, String connectionId, Long clientQueryId) {
        switch (type) {
            case CONNECTION_REQUEST -> {
                String auth = "", clientVer = "", clientPlat = "";
                long minVer = 1, maxVer = 1;
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    switch (fid) {
                        case 1 -> auth = BinaryUtils.readString(buf);
                        case 2 -> clientVer = BinaryUtils.readString(buf);
                        case 3 -> clientPlat = BinaryUtils.readString(buf);
                        case 4 -> minVer = BinaryUtils.readU64(buf);
                        case 5 -> maxVer = BinaryUtils.readU64(buf);
                    }
                }
                return new QuackMessage.ConnectionRequest(connectionId, auth, clientVer, clientPlat, minVer, maxVer);
            }
            case CONNECTION_RESPONSE -> {
                String serverVer = "", serverPlat = "";
                long quackVer = 1;
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    switch (fid) {
                        case 1 -> serverVer = BinaryUtils.readString(buf);
                        case 2 -> serverPlat = BinaryUtils.readString(buf);
                        case 3 -> quackVer = BinaryUtils.readU64(buf);
                    }
                }
                return new QuackMessage.ConnectionResponse(connectionId, serverVer, serverPlat, quackVer);
            }
            case PREPARE_REQUEST -> {
                String sql = "";
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    if (fid == 1) sql = BinaryUtils.readString(buf);
                }
                return new QuackMessage.PrepareRequest(connectionId, clientQueryId, sql);
            }
            case PREPARE_RESPONSE -> {
                List<LogicalTypeId> resultTypes = List.of();
                List<String> resultNames = List.of();
                boolean needsMore = false;
                List<DataChunk> chunks = List.of();
                long uuidHigh = 0, uuidLow = 0;
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    switch (fid) {
                        case 1 -> resultTypes = decodeTypeList(buf);
                        case 2 -> resultNames = decodeStringList(buf);
                        case 3 -> needsMore = BinaryUtils.readBool(buf);
                        case 4 -> chunks = decodeChunkList(buf, resultTypes);
                        case 5 -> {
                            uuidHigh = BinaryUtils.readI64(buf);
                            uuidLow = BinaryUtils.readU64(buf);
                        }
                    }
                }
                return new QuackMessage.PrepareResponse(connectionId, resultTypes, resultNames, needsMore, chunks, uuidHigh, uuidLow);
            }
            case FETCH_REQUEST -> {
                long high = 0, low = 0;
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    if (fid == 1) {
                        high = BinaryUtils.readI64(buf);
                        low = BinaryUtils.readU64(buf);
                    }
                }
                return new QuackMessage.FetchRequest(connectionId, clientQueryId, high, low);
            }
            case FETCH_RESPONSE -> {
                List<DataChunk> chunks = List.of();
                Long batchIndex = null;
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    switch (fid) {
                        case 1 -> chunks = decodeChunkList(buf, List.of());
                        case 2 -> batchIndex = BinaryUtils.readOptionalU64(buf);
                    }
                }
                return new QuackMessage.FetchResponse(chunks, batchIndex, List.of());
            }
            case APPEND_REQUEST -> {
                String schema = "", table = "";
                byte[] rawChunkBytes = null;
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    switch (fid) {
                        case 1 -> schema = BinaryUtils.readString(buf);
                        case 2 -> table = BinaryUtils.readString(buf);
                        case 3 -> {
                            int len = BinaryUtils.readU32(buf);
                            rawChunkBytes = new byte[len];
                            buf.get(rawChunkBytes);
                        }
                    }
                }
                return new QuackMessage.AppendRequest(connectionId, schema, table, rawChunkBytes);
            }
            case DISCONNECT_MESSAGE -> {
                return new QuackMessage.DisconnectMessage(connectionId);
            }
            case SUCCESS_RESPONSE -> {
                return new QuackMessage.SuccessResponse();
            }
            case ERROR_RESPONSE -> {
                String message = "";
                while (buf.hasRemaining()) {
                    int fid = BinaryUtils.readU32(buf);
                    if (fid == 1) message = BinaryUtils.readString(buf);
                }
                return new QuackMessage.ErrorResponse(message);
            }
            default -> {
                return new QuackMessage.ErrorResponse("Unsupported message type: " + type);
            }
        }
    }

    private static List<LogicalTypeId> decodeTypeList(ByteBuffer buf) {
        int count = BinaryUtils.readU32(buf);
        List<LogicalTypeId> result = new ArrayList<>(count);
        for (int i = 0; i < count; i++) {
            result.add(LogicalTypeId.fromValue(BinaryUtils.readU8(buf)));
        }
        return result;
    }

    private static List<String> decodeStringList(ByteBuffer buf) {
        int count = BinaryUtils.readU32(buf);
        List<String> result = new ArrayList<>(count);
        for (int i = 0; i < count; i++) {
            result.add(BinaryUtils.readString(buf));
        }
        return result;
    }

    private static List<DataChunk> decodeChunkList(ByteBuffer buf, List<LogicalTypeId> colTypes) {
        int count = BinaryUtils.readU32(buf);
        List<DataChunk> result = new ArrayList<>(count);
        for (int i = 0; i < count; i++) {
            int len = BinaryUtils.readU32(buf);
            byte[] data = new byte[len];
            buf.get(data);
            result.add(decodeChunk(data, colTypes));
        }
        return result;
    }

    public static DataChunk decodeChunk(byte[] data, List<LogicalTypeId> colTypes) {
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        int rowCount = BinaryUtils.readU32(buf);
        int colCount = BinaryUtils.readU32(buf);
        DataChunk chunk = new DataChunk(colCount);
        chunk.rowCount = rowCount;
        for (int colIdx = 0; colIdx < colCount; colIdx++) {
            LogicalTypeId typeId = colIdx < colTypes.size() ? colTypes.get(colIdx) : LogicalTypeId.VARCHAR;
            for (int row = 0; row < rowCount; row++) {
                Value val = decodeValue(buf, typeId);
                chunk.columns.get(colIdx).add(val);
            }
        }
        return chunk;
    }

    private static Value decodeValue(ByteBuffer buf, LogicalTypeId typeId) {
        int isValid = BinaryUtils.readU8(buf);
        if (isValid == 0) {
            return Value.Null.INSTANCE;
        }
        return switch (typeId) {
            case BOOLEAN -> new Value.BooleanValue(BinaryUtils.readBool(buf));
            case TINYINT -> new Value.Int8((byte) BinaryUtils.readU8(buf));
            case SMALLINT -> new Value.Int16(buf.getShort());
            case INTEGER -> new Value.Int32(buf.getInt());
            case BIGINT, TIMESTAMP, DATE, TIME -> new Value.Int64(BinaryUtils.readI64(buf));
            case UTINYINT -> new Value.UInt8((short) BinaryUtils.readU8(buf));
            case USMALLINT -> new Value.UInt16(BinaryUtils.readU16(buf));
            case UINTEGER -> new Value.UInt32(BinaryUtils.readU32(buf) & 0xFFFFFFFFL);
            case UBIGINT -> new Value.UInt64(java.math.BigInteger.valueOf(BinaryUtils.readU64(buf)));
            case FLOAT -> new Value.Float32(buf.getFloat());
            case DOUBLE, DECIMAL -> new Value.Float64(buf.getDouble());
            case VARCHAR, JSON -> new Value.Varchar(BinaryUtils.readString(buf));
            case BLOB -> {
                int len = BinaryUtils.readU32(buf);
                byte[] bytes = new byte[len];
                buf.get(bytes);
                yield new Value.Blob(bytes);
            }
            case HUGEINT, UUID_TYPE -> {
                long hi = BinaryUtils.readI64(buf);
                long lo = BinaryUtils.readU64(buf);
                yield new Value.Hugeint(hi, lo);
            }
            default -> new Value.Varchar(BinaryUtils.readString(buf));
        };
    }
}
