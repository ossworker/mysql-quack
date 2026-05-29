//===----------------------------------------------------------------------===//
// quack_transaction_manager.hpp
//===----------------------------------------------------------------------===//
#pragma once

#include "duckdb/transaction/transaction_manager.hpp"
#include <map>

namespace duckdb {

class QuackTransactionManager : public TransactionManager {
public:
    explicit QuackTransactionManager(AttachedDatabase &db);

    Transaction &StartTransaction(ClientContext &context) override;
    ErrorData CommitTransaction(ClientContext &context, Transaction &transaction) override;
    void RollbackTransaction(Transaction &transaction) override;
    void Checkpoint(ClientContext &context, bool force = false) override;

private:
    // Map from transaction pointer to its unique_ptr for ownership
    std::map<Transaction*, unique_ptr<Transaction>> active_transactions;
};

} // namespace duckdb
