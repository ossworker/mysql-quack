package com.quack.server.quack.protocol;

import java.util.Arrays;

/**
 * 数据值（与 Rust Value 对应）
 */
public sealed class Value {
    public static final class Null extends Value {
        private Null() {}
        public static final Null INSTANCE = new Null();
    }

    public static final class BooleanValue extends Value {
        public final boolean value;
        public BooleanValue(boolean value) { this.value = value; }
    }

    public static final class Int8 extends Value {
        public final byte value;
        public Int8(byte value) { this.value = value; }
    }

    public static final class Int16 extends Value {
        public final short value;
        public Int16(short value) { this.value = value; }
    }

    public static final class Int32 extends Value {
        public final int value;
        public Int32(int value) { this.value = value; }
    }

    public static final class Int64 extends Value {
        public final long value;
        public Int64(long value) { this.value = value; }
    }

    public static final class UInt8 extends Value {
        public final short value;
        public UInt8(short value) { this.value = value; }
    }

    public static final class UInt16 extends Value {
        public final int value;
        public UInt16(int value) { this.value = value; }
    }

    public static final class UInt32 extends Value {
        public final long value;
        public UInt32(long value) { this.value = value; }
    }

    public static final class UInt64 extends Value {
        public final java.math.BigInteger value;
        public UInt64(java.math.BigInteger value) { this.value = value; }
    }

    public static final class Float32 extends Value {
        public final float value;
        public Float32(float value) { this.value = value; }
    }

    public static final class Float64 extends Value {
        public final double value;
        public Float64(double value) { this.value = value; }
    }

    public static final class Varchar extends Value {
        public final String value;
        public Varchar(String value) { this.value = value; }
    }

    public static final class Blob extends Value {
        public final byte[] value;
        public Blob(byte[] value) { this.value = value; }
    }

    public static final class Hugeint extends Value {
        public final long high;
        public final long low;
        public Hugeint(long high, long low) { this.high = high; this.low = low; }
    }

    private Value() {}
}
