package com.quack.server.config;

import org.duckdb.DuckDBConnection;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;

import javax.sql.DataSource;
import java.sql.*;
import java.util.Map;
import java.util.Properties;
import java.util.concurrent.Executor;

@Configuration
public class DuckDbConfig {

    @Value("${database.backend:duckdb}")
    private String databaseBackend;

    // DuckDB config
    @Value("${duckdb.path::memory:}")
    private String dbPath;

    @Value("${duckdb.read-only:false}")
    private boolean readOnly;

    // MySQL config
    @Value("${mysql.host:localhost}")
    private String mysqlHost;

    @Value("${mysql.port:3306}")
    private int mysqlPort;

    @Value("${mysql.database:}")
    private String mysqlDatabase;

    @Value("${mysql.username:}")
    private String mysqlUsername;

    @Value("${mysql.password:}")
    private String mysqlPassword;

    @Value("${mysql.url:}")
    private String mysqlUrl;

    /**
     * 共享的主 DuckDB 连接（仅 DuckDB 后端使用）。
     * 通过 DuckDBConnection.duplicate() 派生新连接，所有连接共享同一数据库实例。
     */
    private DuckDBConnection sharedDuckDbConnection;

    @Bean
    public DataSource dataSource() throws SQLException {
        return new DuckDbDataSource(newConnection());
    }

    /**
     * 创建新的 JDBC 连接（供 quack 会话独立使用）
     * DuckDB 后端：通过 duplicate() 共享同一数据库实例
     * MySQL 后端：创建独立的 MySQL 连接
     */
    public synchronized java.sql.Connection newConnection() throws SQLException {
        if ("mysql".equalsIgnoreCase(databaseBackend)) {
            return createMysqlConnection();
        }
        return createOrDuplicateDuckDbConnection();
    }

    private synchronized java.sql.Connection createOrDuplicateDuckDbConnection() throws SQLException {
        if (sharedDuckDbConnection == null || sharedDuckDbConnection.isClosed()) {
            // 首次或重新创建主连接
            String url = "jdbc:duckdb:" + dbPath;
            sharedDuckDbConnection = (DuckDBConnection) java.sql.DriverManager.getConnection(url);
        }
        // duplicate() 返回共享同一 DuckDB 数据库实例的新连接
        return sharedDuckDbConnection.duplicate();
    }

    private java.sql.Connection createMysqlConnection() throws SQLException {
        String url;
        if (mysqlUrl != null && !mysqlUrl.isEmpty()) {
            url = mysqlUrl;
        } else {
            url = String.format("jdbc:mysql://%s:%d/%s?useSSL=false&serverTimezone=UTC&allowPublicKeyRetrieval=true",
                    mysqlHost, mysqlPort, mysqlDatabase);
        }
        return java.sql.DriverManager.getConnection(url, mysqlUsername, mysqlPassword);
    }

    /**
     * DuckDB DataSource：始终复用同一个 Connection（适合单连接嵌入式场景）。
     * 返回的 CloseableConnection 包装器使 try-with-resources 不会真正关闭连接。
     * DuckDB Connection 不是线程安全的，因此 Service 层需要加锁。
     */
    public static class DuckDbDataSource implements DataSource {
        private final java.sql.Connection connection;

        public DuckDbDataSource(java.sql.Connection connection) {
            this.connection = connection;
        }

        @Override
        public java.sql.Connection getConnection() {
            return new CloseableConnection(connection);
        }

        @Override
        public java.sql.Connection getConnection(String username, String password) {
            return new CloseableConnection(connection);
        }

        @Override public java.io.PrintWriter getLogWriter() { return null; }
        @Override public void setLogWriter(java.io.PrintWriter out) {}
        @Override public void setLoginTimeout(int seconds) {}
        @Override public int getLoginTimeout() { return 0; }
        @Override public java.util.logging.Logger getParentLogger() { return null; }
        @Override public <T> T unwrap(Class<T> iface) { return null; }
        @Override public boolean isWrapperFor(Class<?> iface) { return false; }
    }

    /**
     * Connection 装饰器：close() 变为空操作，防止 try-with-resources 关闭唯一连接。
     */
    public static class CloseableConnection implements java.sql.Connection {
        private final java.sql.Connection delegate;

        public CloseableConnection(java.sql.Connection delegate) {
            this.delegate = delegate;
        }

        @Override public void close() { /* no-op: don't close the shared connection */ }

        // 委托所有其他方法
        @Override public Statement createStatement() throws SQLException { return delegate.createStatement(); }
        @Override public PreparedStatement prepareStatement(String sql) throws SQLException { return delegate.prepareStatement(sql); }
        @Override public CallableStatement prepareCall(String sql) throws SQLException { return delegate.prepareCall(sql); }
        @Override public String nativeSQL(String sql) throws SQLException { return delegate.nativeSQL(sql); }
        @Override public void setAutoCommit(boolean autoCommit) throws SQLException { delegate.setAutoCommit(autoCommit); }
        @Override public boolean getAutoCommit() throws SQLException { return delegate.getAutoCommit(); }
        @Override public void commit() throws SQLException { delegate.commit(); }
        @Override public void rollback() throws SQLException { delegate.rollback(); }
        @Override public boolean isClosed() throws SQLException { return delegate.isClosed(); }
        @Override public DatabaseMetaData getMetaData() throws SQLException { return delegate.getMetaData(); }
        @Override public void setReadOnly(boolean readOnly) throws SQLException { delegate.setReadOnly(readOnly); }
        @Override public boolean isReadOnly() throws SQLException { return delegate.isReadOnly(); }
        @Override public void setCatalog(String catalog) throws SQLException { delegate.setCatalog(catalog); }
        @Override public String getCatalog() throws SQLException { return delegate.getCatalog(); }
        @Override public void setTransactionIsolation(int level) throws SQLException { delegate.setTransactionIsolation(level); }
        @Override public int getTransactionIsolation() throws SQLException { return delegate.getTransactionIsolation(); }
        @Override public SQLWarning getWarnings() throws SQLException { return delegate.getWarnings(); }
        @Override public void clearWarnings() throws SQLException { delegate.clearWarnings(); }
        @Override public Statement createStatement(int resultSetType, int resultSetConcurrency) throws SQLException { return delegate.createStatement(resultSetType, resultSetConcurrency); }
        @Override public PreparedStatement prepareStatement(String sql, int resultSetType, int resultSetConcurrency) throws SQLException { return delegate.prepareStatement(sql, resultSetType, resultSetConcurrency); }
        @Override public CallableStatement prepareCall(String sql, int resultSetType, int resultSetConcurrency) throws SQLException { return delegate.prepareCall(sql, resultSetType, resultSetConcurrency); }
        @Override public Map<String, Class<?>> getTypeMap() throws SQLException { return delegate.getTypeMap(); }
        @Override public void setTypeMap(Map<String, Class<?>> map) throws SQLException { delegate.setTypeMap(map); }
        @Override public void setHoldability(int holdability) throws SQLException { delegate.setHoldability(holdability); }
        @Override public int getHoldability() throws SQLException { return delegate.getHoldability(); }
        @Override public Savepoint setSavepoint() throws SQLException { return delegate.setSavepoint(); }
        @Override public Savepoint setSavepoint(String name) throws SQLException { return delegate.setSavepoint(name); }
        @Override public void rollback(Savepoint savepoint) throws SQLException { delegate.rollback(savepoint); }
        @Override public void releaseSavepoint(Savepoint savepoint) throws SQLException { delegate.releaseSavepoint(savepoint); }
        @Override public Statement createStatement(int resultSetType, int resultSetConcurrency, int resultSetHoldability) throws SQLException { return delegate.createStatement(resultSetType, resultSetConcurrency, resultSetHoldability); }
        @Override public PreparedStatement prepareStatement(String sql, int resultSetType, int resultSetConcurrency, int resultSetHoldability) throws SQLException { return delegate.prepareStatement(sql, resultSetType, resultSetConcurrency, resultSetHoldability); }
        @Override public CallableStatement prepareCall(String sql, int resultSetType, int resultSetConcurrency, int resultSetHoldability) throws SQLException { return delegate.prepareCall(sql, resultSetType, resultSetConcurrency, resultSetHoldability); }
        @Override public PreparedStatement prepareStatement(String sql, int autoGeneratedKeys) throws SQLException { return delegate.prepareStatement(sql, autoGeneratedKeys); }
        @Override public PreparedStatement prepareStatement(String sql, int[] columnIndexes) throws SQLException { return delegate.prepareStatement(sql, columnIndexes); }
        @Override public PreparedStatement prepareStatement(String sql, String[] columnNames) throws SQLException { return delegate.prepareStatement(sql, columnNames); }
        @Override public Clob createClob() throws SQLException { return delegate.createClob(); }
        @Override public Blob createBlob() throws SQLException { return delegate.createBlob(); }
        @Override public NClob createNClob() throws SQLException { return delegate.createNClob(); }
        @Override public SQLXML createSQLXML() throws SQLException { return delegate.createSQLXML(); }
        @Override public boolean isValid(int timeout) throws SQLException { return delegate.isValid(timeout); }
        @Override public void setClientInfo(String name, String value) throws SQLClientInfoException { delegate.setClientInfo(name, value); }
        @Override public void setClientInfo(Properties properties) throws SQLClientInfoException { delegate.setClientInfo(properties); }
        @Override public String getClientInfo(String name) throws SQLException { return delegate.getClientInfo(name); }
        @Override public Properties getClientInfo() throws SQLException { return delegate.getClientInfo(); }
        @Override public Array createArrayOf(String typeName, Object[] elements) throws SQLException { return delegate.createArrayOf(typeName, elements); }
        @Override public Struct createStruct(String typeName, Object[] attributes) throws SQLException { return delegate.createStruct(typeName, attributes); }
        @Override public void setSchema(String schema) throws SQLException { delegate.setSchema(schema); }
        @Override public String getSchema() throws SQLException { return delegate.getSchema(); }
        @Override public void abort(Executor executor) throws SQLException { delegate.abort(executor); }
        @Override public void setNetworkTimeout(Executor executor, int milliseconds) throws SQLException { delegate.setNetworkTimeout(executor, milliseconds); }
        @Override public int getNetworkTimeout() throws SQLException { return delegate.getNetworkTimeout(); }
        @Override public <T> T unwrap(Class<T> iface) throws SQLException { return delegate.unwrap(iface); }
        @Override public boolean isWrapperFor(Class<?> iface) throws SQLException { return delegate.isWrapperFor(iface); }
    }
}
