package com.quack.server.model;

import java.util.List;
import java.util.Map;

public class QueryResponse {
    private boolean success;
    private String message;
    private List<String> columns;
    private List<Map<String, Object>> rows;
    private int rowCount;

    public QueryResponse() {}

    public boolean isSuccess() {
        return success;
    }

    public void setSuccess(boolean success) {
        this.success = success;
    }

    public String getMessage() {
        return message;
    }

    public void setMessage(String message) {
        this.message = message;
    }

    public List<String> getColumns() {
        return columns;
    }

    public void setColumns(List<String> columns) {
        this.columns = columns;
    }

    public List<Map<String, Object>> getRows() {
        return rows;
    }

    public void setRows(List<Map<String, Object>> rows) {
        this.rows = rows;
    }

    public int getRowCount() {
        return rowCount;
    }

    public void setRowCount(int rowCount) {
        this.rowCount = rowCount;
    }

    public static QueryResponse ok(List<String> columns, List<Map<String, Object>> rows) {
        QueryResponse r = new QueryResponse();
        r.setSuccess(true);
        r.setColumns(columns);
        r.setRows(rows);
        r.setRowCount(rows != null ? rows.size() : 0);
        return r;
    }

    public static QueryResponse error(String message) {
        QueryResponse r = new QueryResponse();
        r.setSuccess(false);
        r.setMessage(message);
        return r;
    }
}
