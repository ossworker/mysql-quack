package com.quack.server.quack.protocol;

import java.util.ArrayList;
import java.util.List;

/**
 * 列式数据块（与 Rust DataChunk 对应）
 */
public class DataChunk {
    public final List<List<Value>> columns;
    public int rowCount;

    public DataChunk(int colCount) {
        this.columns = new ArrayList<>(colCount);
        for (int i = 0; i < colCount; i++) {
            this.columns.add(new ArrayList<>());
        }
        this.rowCount = 0;
    }

    public DataChunk() {
        this.columns = new ArrayList<>();
        this.rowCount = 0;
    }
}
