package com.quack.server.quack.protocol;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;

/**
 * 小端字节读写工具
 */
public final class BinaryUtils {
    private BinaryUtils() {}

    public static void writeU8(ByteBuffer buf, int v) {
        buf.put((byte) v);
    }

    public static void writeU16(ByteBuffer buf, int v) {
        buf.putShort((short) v);
    }

    public static void writeU32(ByteBuffer buf, int v) {
        buf.putInt(v);
    }

    public static void writeU64(ByteBuffer buf, long v) {
        buf.putLong(v);
    }

    public static void writeI64(ByteBuffer buf, long v) {
        buf.putLong(v);
    }

    public static void writeString(ByteBuffer buf, String s) {
        byte[] bytes = s.getBytes(StandardCharsets.UTF_8);
        writeU32(buf, bytes.length);
        buf.put(bytes);
    }

    public static void writeOptionalU64(ByteBuffer buf, Long v) {
        if (v == null) {
            writeU64(buf, 0xFFFFFFFFFFFFFFFFL);
        } else {
            writeU64(buf, v);
        }
    }

    public static void writeBool(ByteBuffer buf, boolean v) {
        writeU8(buf, v ? 1 : 0);
    }

    public static void writeFieldId(ByteBuffer buf, int id) {
        writeU32(buf, id);
    }

    public static int readU8(ByteBuffer buf) {
        return buf.get() & 0xFF;
    }

    public static int readU16(ByteBuffer buf) {
        return buf.getShort() & 0xFFFF;
    }

    public static int readU32(ByteBuffer buf) {
        return buf.getInt();
    }

    public static long readU64(ByteBuffer buf) {
        return buf.getLong();
    }

    public static long readI64(ByteBuffer buf) {
        return buf.getLong();
    }

    public static String readString(ByteBuffer buf) {
        int len = readU32(buf);
        byte[] bytes = new byte[len];
        buf.get(bytes);
        return new String(bytes, StandardCharsets.UTF_8);
    }

    public static Long readOptionalU64(ByteBuffer buf) {
        long v = readU64(buf);
        return v == 0xFFFFFFFFFFFFFFFFL ? null : v;
    }

    public static boolean readBool(ByteBuffer buf) {
        return readU8(buf) != 0;
    }

    public static byte[] blockToBytes(ByteBuffer payload) {
        byte[] data = new byte[payload.position()];
        payload.flip();
        payload.get(data);
        ByteBuffer out = ByteBuffer.allocate(4 + data.length).order(ByteOrder.LITTLE_ENDIAN);
        out.putInt(data.length);
        out.put(data);
        return out.array();
    }

    public static byte[] emptyBlock() {
        ByteBuffer buf = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN);
        buf.putInt(0);
        return buf.array();
    }
}
