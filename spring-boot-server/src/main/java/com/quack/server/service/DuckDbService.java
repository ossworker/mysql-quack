package com.quack.server.service;

import com.quack.server.model.ColumnInfo;
import com.quack.server.model.QueryResponse;
import com.quack.server.model.ExecuteResponse;
import com.quack.server.model.TableInfo;
import org.springframework.stereotype.Service;

import javax.sql.DataSource;
import java.sql.*;
import java.util.*;

@Service
public class DuckDbService {

    private final DataSource dataSource;

    public DuckDbService(DataSource dataSource) {
        this.dataSource = dataSource;
    }

    /**
     * 所有方法加 synchronized，因为 DuckDB Connection 不是线程安全的，
     * 而 DataSource 返回的是同一个 Connection。
     */
    public synchronized QueryResponse query(String sql) {
        try (Connection conn = dataSource.getConnection();
             Statement stmt = conn.createStatement();
             ResultSet rs = stmt.executeQuery(sql)) {

            ResultSetMetaData meta = rs.getMetaData();
            int colCount = meta.getColumnCount();
            List<String> columns = new ArrayList<>();
            for (int i = 1; i <= colCount; i++) {
                columns.add(meta.getColumnLabel(i));
            }

            List<Map<String, Object>> rows = new ArrayList<>();
            while (rs.next()) {
                Map<String, Object> row = new LinkedHashMap<>();
                for (int i = 1; i <= colCount; i++) {
                    row.put(columns.get(i - 1), rs.getObject(i));
                }
                rows.add(row);
            }

            return QueryResponse.ok(columns, rows);
        } catch (SQLException e) {
            return QueryResponse.error(e.getMessage());
        }
    }

    public synchronized ExecuteResponse execute(String sql) {
        try (Connection conn = dataSource.getConnection();
             Statement stmt = conn.createStatement()) {
            int affected = stmt.executeUpdate(sql);
            return ExecuteResponse.ok(affected);
        } catch (SQLException e) {
            return ExecuteResponse.error(e.getMessage());
        }
    }

    public synchronized List<String> listTables() {
        List<String> tables = new ArrayList<>();
        try (Connection conn = dataSource.getConnection();
             Statement stmt = conn.createStatement();
             ResultSet rs = stmt.executeQuery("SHOW TABLES")) {
            while (rs.next()) {
                tables.add(rs.getString(1));
            }
        } catch (SQLException e) {
            throw new RuntimeException(e);
        }
        return tables;
    }

    public synchronized TableInfo getTableSchema(String tableName) {
        List<ColumnInfo> columns = new ArrayList<>();
        try (Connection conn = dataSource.getConnection();
             ResultSet rs = conn.getMetaData().getColumns(null, null, tableName, "%")) {
            while (rs.next()) {
                columns.add(new ColumnInfo(
                        rs.getString("COLUMN_NAME"),
                        rs.getString("TYPE_NAME")
                ));
            }
        } catch (SQLException e) {
            throw new RuntimeException(e);
        }
        return new TableInfo(tableName, columns);
    }
}
