package com.quack.server.model;

public class ExecuteResponse {
    private boolean success;
    private String message;
    private int affectedRows;

    public ExecuteResponse() {}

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

    public int getAffectedRows() {
        return affectedRows;
    }

    public void setAffectedRows(int affectedRows) {
        this.affectedRows = affectedRows;
    }

    public static ExecuteResponse ok(int affectedRows) {
        ExecuteResponse r = new ExecuteResponse();
        r.setSuccess(true);
        r.setAffectedRows(affectedRows);
        return r;
    }

    public static ExecuteResponse error(String message) {
        ExecuteResponse r = new ExecuteResponse();
        r.setSuccess(false);
        r.setMessage(message);
        return r;
    }
}
