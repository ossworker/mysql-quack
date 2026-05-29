package com.quack.server.quack.protocol;

/**
 * Quack 消息类型（与 Rust 端 u8 值对应）
 */
public enum MessageType {
    INVALID(0),
    CONNECTION_REQUEST(1),
    CONNECTION_RESPONSE(2),
    PREPARE_REQUEST(3),
    PREPARE_RESPONSE(4),
    FETCH_REQUEST(7),
    FETCH_RESPONSE(8),
    APPEND_REQUEST(9),
    SUCCESS_RESPONSE(10),
    DISCONNECT_MESSAGE(11),
    ERROR_RESPONSE(100);

    private final int value;

    MessageType(int value) {
        this.value = value;
    }

    public int getValue() {
        return value;
    }

    public static MessageType fromValue(int value) {
        for (MessageType type : values()) {
            if (type.value == value) {
                return type;
            }
        }
        return INVALID;
    }
}
