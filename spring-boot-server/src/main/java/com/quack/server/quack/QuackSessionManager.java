package com.quack.server.quack;

import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Component;

import java.sql.Connection;
import java.sql.SQLException;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;

/**
 * Quack 会话管理器
 */
@Component
public class QuackSessionManager {

    private final String token;
    private final int maxSessions;
    private final long sessionTimeoutMs;
    private final com.quack.server.config.DuckDbConfig duckDbConfig;

    private final Map<String, QuackSession> sessions = new ConcurrentHashMap<>();
    private final ScheduledExecutorService cleanupExecutor = Executors.newSingleThreadScheduledExecutor();

    public QuackSessionManager(
            @Value("${quack.token:}") String token,
            @Value("${quack.max-sessions:100}") int maxSessions,
            @Value("${quack.session-timeout-minutes:30}") int sessionTimeoutMinutes,
            com.quack.server.config.DuckDbConfig duckDbConfig) {
        this.token = token;
        this.maxSessions = maxSessions;
        this.sessionTimeoutMs = sessionTimeoutMinutes * 60L * 1000L;
        this.duckDbConfig = duckDbConfig;

        // 启动定时清理线程
        cleanupExecutor.scheduleAtFixedRate(this::cleanupExpiredSessions, 60, 60, TimeUnit.SECONDS);
    }

    public boolean validateToken(String authToken) {
        if (token == null || token.isEmpty()) {
            return true;
        }
        return timingSafeEqual(authToken, token);
    }

    public QuackSession createSession() throws SQLException {
        if (sessions.size() >= maxSessions) {
            throw new IllegalStateException("Maximum number of sessions reached: " + maxSessions);
        }
        String sessionId = UUID.randomUUID().toString().replace("-", "");
        Connection conn = duckDbConfig.newConnection();
        QuackSession session = new QuackSession(sessionId, conn);
        sessions.put(sessionId, session);
        return session;
    }

    public QuackSession getSession(String sessionId) {
        return sessions.get(sessionId);
    }

    public boolean removeSession(String sessionId) {
        QuackSession session = sessions.remove(sessionId);
        if (session != null) {
            try {
                session.connection.close();
            } catch (SQLException e) {
                // ignore
            }
            return true;
        }
        return false;
    }

    public int connectionCount() {
        return sessions.size();
    }

    private void cleanupExpiredSessions() {
        long now = System.currentTimeMillis();
        for (Map.Entry<String, QuackSession> entry : sessions.entrySet()) {
            if (now - entry.getValue().lastActivity > sessionTimeoutMs) {
                removeSession(entry.getKey());
            }
        }
    }

    private static boolean timingSafeEqual(String a, String b) {
        if (a.length() != b.length()) {
            return false;
        }
        byte[] aBytes = a.getBytes(java.nio.charset.StandardCharsets.UTF_8);
        byte[] bBytes = b.getBytes(java.nio.charset.StandardCharsets.UTF_8);
        int result = 0;
        for (int i = 0; i < aBytes.length; i++) {
            result |= aBytes[i] ^ bBytes[i];
        }
        return result == 0;
    }
}
