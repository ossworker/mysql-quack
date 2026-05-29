package com.quack.server.quack;

import com.quack.server.quack.protocol.QuackMessage;
import com.quack.server.quack.protocol.QuackMessageEncoder;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;

/**
 * Quack 协议 HTTP 接入层
 */
@RestController
@RequestMapping("/quack")
public class QuackProtocolController {

    private final QuackProtocolService protocolService;

    public QuackProtocolController(QuackProtocolService protocolService) {
        this.protocolService = protocolService;
    }

    @PostMapping(consumes = "application/vnd.duckdb", produces = "application/vnd.duckdb")
    public ResponseEntity<byte[]> handleQuackRequest(@RequestBody byte[] body) {
        QuackMessage response = protocolService.handleMessage(body);
        byte[] responseBytes = QuackMessageEncoder.encode(response);
        return ResponseEntity.ok()
                .header("Content-Type", "application/vnd.duckdb")
                .header("Access-Control-Allow-Origin", "*")
                .body(responseBytes);
    }
}
