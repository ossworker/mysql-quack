//===----------------------------------------------------------------------===//
// quack_transaction_manager.cpp
//===----------------------------------------------------------------------===//
#include "quack_transaction_manager.hpp"

#include "duckdb/common/exception.hpp"
#include "duckdb/transaction/transaction.hpp"

namespace duckdb {

QuackTransactionManager::QuackTransactionManager(AttachedDatabase &db)
    : TransactionManager(db) {
}

Transaction &QuackTransactionManager::StartTransaction(ClientContext &context) {
    auto transaction = make_uniq<Transaction>(*this, context);
    auto &ref = *transaction;
    auto *ptr = transaction.get();
    active_transactions[ptr] = std::move(transaction);
    return ref;
}

ErrorData QuackTransactionManager::CommitTransaction(ClientContext &context, Transaction &transaction) {
    active_transactions.erase(&transaction);
    return ErrorData{};
}

void QuackTransactionManager::RollbackTransaction(Transaction &transaction) {
    active_transactions.erase(&transaction);
}

void QuackTransactionManager::Checkpoint(ClientContext &context, bool force) {
    // No-op for read-only catalog
}

} // namespace duckdb
