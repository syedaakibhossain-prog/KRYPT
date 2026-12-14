# 15. Methods & `impl` Blocks

Use `impl TypeName:` to attach **associated functions** (constructors/factories) and **methods** to any `struct`, `enum`, or primitive type.

### The Four Method Forms

```krypt
struct BankAccount:
    owner: str
    balance: i64

impl BankAccount:
    # 1. Associated function (called as BankAccount.open(...))
    def open(owner: str, deposit: i64) -> BankAccount:
        return BankAccount(owner: owner, balance: deposit)

    # 2. Shared borrow receiver (read-only)
    def balance(&self) -> i64:
        return self.balance

    # 3. Mutable borrow receiver (mutates in place)
    def deposit(&mut self, amount: i64):
        self.balance += amount

    # 4. By-value receiver (consumes / moves self if non-Copy)
    def close(self) -> i64:
        return self.balance

def main():
    let mut acct = BankAccount.open("Aakib", 500)
    acct.deposit(250)
    println("balance = {}", acct.balance())
    let final_cash = acct.close()
    println("closed with {}", final_cash)
```

Inside `impl` and `trait`, the keyword `Self` refers to the implementing type (for example `def clone(&self) -> Self`).
