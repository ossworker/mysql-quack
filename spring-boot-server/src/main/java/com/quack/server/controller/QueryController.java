package com.quack.server.controller;

import com.quack.server.model.*;
import com.quack.server.service.DuckDbService;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.*;

import java.util.List;

@RestController
@RequestMapping("/api/v1")
public class QueryController {

    private final DuckDbService duckDbService;

    public QueryController(DuckDbService duckDbService) {
        this.duckDbService = duckDbService;
    }

    @GetMapping("/health")
    public ResponseEntity<String> health() {
        return ResponseEntity.ok("ok");
    }

    @PostMapping("/query")
    public ResponseEntity<QueryResponse> query(@RequestBody QueryRequest request) {
        QueryResponse resp = duckDbService.query(request.getSql());
        return ResponseEntity.ok(resp);
    }

    @PostMapping("/execute")
    public ResponseEntity<ExecuteResponse> execute(@RequestBody QueryRequest request) {
        ExecuteResponse resp = duckDbService.execute(request.getSql());
        return ResponseEntity.ok(resp);
    }

    @GetMapping("/tables")
    public ResponseEntity<List<String>> listTables() {
        return ResponseEntity.ok(duckDbService.listTables());
    }

    @GetMapping("/tables/{name}/schema")
    public ResponseEntity<TableInfo> getTableSchema(@PathVariable String name) {
        return ResponseEntity.ok(duckDbService.getTableSchema(name));
    }
}
