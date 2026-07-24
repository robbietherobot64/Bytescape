# Session 0: Rust Fundamentals (Before the Codebase)

## What is Rust?

Rust is a compiled, statically-typed language. Your code gets compiled to machine code (like C/C++), not interpreted (like Python/JavaScript). The compiler catches most bugs at compile time, not runtime.

```bash
# Compile
rustc main.rs          # produces ./main binary

# Or with Cargo (Rust's package manager)
cargo build            # compiles to target/debug/
cargo build --release  # optimized, compiles to target/release/
cargo run              # compiles + runs
```

## Ownership — Rust's Core Concept

Rust has a rule: **each value has exactly one owner**. When the owner goes out of scope, the value is dropped (freed).

```rust
fn main() {
    let s1 = String::from("hello");  // s1 owns the String
    let s2 = s1;                     // ownership MOVES to s2
    // println!("{}", s1);           // ERROR: s1 no longer owns the value
    println!("{}", s2);              // OK: s2 owns it now
}
```

This is different from most languages. In Python, `s2 = s1` makes both variables point to the same data. In Rust, `s2 = s1` transfers ownership — s1 becomes invalid.

### Why does Rust do this?

Memory safety without a garbage collector. Rust knows exactly when to free memory (when the owner goes out of scope). No GC pauses, no dangling pointers, no use-after-free bugs.

## Borrowing — Using a Value Without Owning It

Often you want to use a value without taking ownership. You **borrow** it with `&`:

```rust
fn print_string(s: &String) {  // borrows s — doesn't own it
    println!("{}", s);
}

fn main() {
    let s1 = String::from("hello");
    print_string(&s1);   // lend s1 to the function
    println!("{}", s1);   // still valid — we only lent it
}
```

### Mutable borrowing

You can also mutably borrow with `&mut`:

```rust
fn add_world(s: &mut String) {
    s.push_str(" world");
}

fn main() {
    let mut s1 = String::from("hello");
    add_world(&mut s1);    // mutable borrow
    println!("{}", s1);    // prints "hello world"
}
```

### The borrowing rules

1. You can have **either** one `&mut` **or** any number of `&` references at a time
2. References must always be valid (no dangling pointers)

```rust
let mut s = String::from("hello");
let r1 = &s;        // OK — immutable borrow
let r2 = &s;        // OK — another immutable borrow
// let r3 = &mut s; // ERROR: can't mutably borrow while immutable borrows exist
println!("{} {}", r1, r2);
// r1 and r2 go out of scope here
let r3 = &mut s;    // OK: no other borrows exist now
```

## The Type System

### Primitive types

```rust
let x: i32 = 42;          // 32-bit signed integer
let y: f64 = 3.14;        // 64-bit float
let b: bool = true;       // boolean
let c: char = 'a';        // character (4 bytes, Unicode)
let s: &str = "hello";    // string slice (borrowed)
```

### Structs (like classes without inheritance)

```rust
struct User {
    id: uuid::Uuid,
    username: String,
    email: String,
}

impl User {
    fn new(username: String, email: String) -> Self {
        User {
            id: uuid::Uuid::new_v4(),
            username,
            email,
        }
    }

    fn display(&self) -> String {
        format!("{} ({})", self.username, self.email)
    }
}

let user = User::new("korendian".into(), "k@example.com".into());
println!("{}", user.display());
```

### Enums (tagged unions)

```rust
enum IdentityType {
    Bytescape,
    Linked(uuid::Uuid),  // variant can hold data
}

let identity = IdentityType::Linked(some_uuid);

match identity {
    IdentityType::Bytescape => println!("Using Bytescape identity"),
    IdentityType::Linked(id) => println!("Using linked account {}", id),
}
```

### Option — handling "might not exist"

Rust has no `null`. Instead, `Option<T>`:

```rust
enum Option<T> {
    Some(T),   // value exists
    None,      // value doesn't exist
}

let maybe_user: Option<User> = find_user("korendian");

match maybe_user {
    Some(user) => println!("Found: {}", user.username),
    None => println!("User not found"),
}

// Or use .unwrap() to get the value (panics if None)
let user = maybe_user.unwrap();  // crashes if None

// Or use ? to propagate None upward (see error handling below)
let user = maybe_user?;  // returns None from the enclosing function if None
```

### Result — handling "might fail"

```rust
enum Result<T, E> {
    Ok(T),    // success with value
    Err(E),   // failure with error
}

fn divide(a: f64, b: f64) -> Result<f64, String> {
    if b == 0.0 {
        Err("Division by zero".into())
    } else {
        Ok(a / b)
    }
}

let result = divide(10.0, 3.0);
match result {
    Ok(value) => println!("Result: {}", value),
    Err(e) => println!("Error: {}", e),
}
```

## The `?` Operator — Error Propagation

The `?` operator is syntactic sugar for "if this fails, return the error early":

```rust
fn get_user_email(db: &PgPool, user_id: uuid::Uuid) -> Result<String, sqlx::Error> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT email FROM users WHERE id = $1"
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?;  // if this fails, return Err(sqlx::Error) immediately

    match row {
        Some((email,)) => Ok(email),
        None => Err(sqlx::Error::RowNotFound),
    }
}
```

Without `?`, you'd write:

```rust
fn get_user_email(db: &PgPool, user_id: uuid::Uuid) -> Result<String, sqlx::Error> {
    let result = sqlx::query_as::<_, (String,)>(
        "SELECT email FROM users WHERE id = $1"
    )
    .bind(user_id)
    .fetch_optional(db)
    .await;

    let row = match result {
        Ok(row) => row,
        Err(e) => return Err(e),  // early return on error
    };

    match row {
        Some((email,)) => Ok(email),
        None => Err(sqlx::Error::RowNotFound),
    }
}
```

The `?` version is cleaner. In our codebase, you'll see `?` everywhere.

## Async/Await — Non-blocking Operations

Rust uses `async/await` for non-blocking I/O (like database queries, HTTP requests):

```rust
async fn get_user(db: &PgPool, id: uuid::Uuid) -> Result<User, sqlx::Error> {
    let user = sqlx::query_as::<_, User>(
        "SELECT * FROM users WHERE id = $1"
    )
    .bind(id)
    .fetch_one(db)
    .await?;  // .await makes this non-blocking

    Ok(user)
}
```

### How it works:

1. `async fn` returns a `Future` (not the value itself)
2. `.await` tells Rust: "run this, and while it's waiting (e.g., for DB response), let other tasks run"
3. The `tokio` runtime manages these tasks (our codebase uses `tokio::spawn` for background tasks)

### In our codebase:

```rust
// Handler is async — runs on tokio runtime
async fn create_post_handler(
    State(state): State<AppState>,
    Extension(user_id): Extension<uuid::Uuid>,
    Json(req): Json<CreatePostRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    // Every database call is async + awaited
    let post = db::posts::PostRow::create(&state.db, user_id, &req.content, visibility)
        .await
        .map_err(AppError::Database)?;

    // HTTP requests are async + awaited
    let http_response = http.get(&url).send().await?;

    Ok(Json(serde_json::json!({ "post": post })))
}
```

## Traits — Rust's Interfaces

Traits define shared behavior (like interfaces in other languages):

```rust
trait Display {
    fn display(&self) -> String;
}

struct User {
    username: String,
}

impl Display for User {
    fn display(&self) -> String {
        format!("@{}", self.username)
    }
}

fn print_it(item: &impl Display) {
    println!("{}", item.display());
}
```

### In our codebase:

The `RepoStorage` trait from rsky-repo defines the interface for storing PDS data:

```rust
// From rsky-repo (external crate)
pub trait RepoStorage {
    async fn get_blocks(&self, cids: Vec<Cid>) -> Result<Vec<(Cid, Vec<u8>)>>;
    async fn put_blocks(&self, blocks: Vec<(Cid, Vec<u8>)>) -> Result<()>;
    async fn get_root(&self, did: &str) -> Result<Option<Cid>>;
    async fn put_root(&self, did: &str, root: Cid) -> Result<()>;
}

// Our implementation (SqlxPostgresStorage) implements this trait
impl RepoStorage for SqlxPostgresStorage {
    async fn get_blocks(&self, cids: Vec<Cid>) -> Result<Vec<(Cid, Vec<u8>)>> {
        // Query pds_ipld_blocks table
    }
    // ... other methods
}
```

## Lifetimes — References Must Be Valid

Lifetimes ensure references don't outlive the data they point to:

```rust
// 'a means: the returned reference lives as long as both inputs
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}
```

In practice, the compiler usually infers lifetimes automatically. You'll rarely see explicit lifetime annotations in our codebase — mostly in function signatures where the compiler needs help.

## Macros — Code That Writes Code

Rust macros look like function calls but with `!`:

```rust
println!("Hello {}", name);           // macro — expands at compile time
vec![1, 2, 3];                         // macro — creates a Vec
serde_json::json!({"key": "value"});  // macro — creates JSON Value

// Our codebase uses:
tracing::info!("PDS createRecord: {}", uri);  // logging macro
```

### `#[derive]` macro — auto-implementing traits:

```rust
#[derive(Debug, Clone, sqlx::FromRow)]  // auto-generates Debug, Clone, FromRow impls
struct User {
    id: uuid::Uuid,
    username: String,
}
```

## Cargo — The Package Manager

`Cargo.toml` declares dependencies:

```toml
[dependencies]
axum = "0.7"           # web framework
sqlx = { version = "0.8", features = ["runtime-tokio", "postgres"] }
tokio = { version = "1", features = ["full"] }  # async runtime
serde = { version = "1", features = ["derive"] } # JSON serialization
uuid = { version = "1", features = ["v4"] }      # UUID generation
```

`cargo build` downloads and compiles these dependencies. `Cargo.lock` pins exact versions.

## How This Maps to Our Codebase

| Concept | Where you'll see it |
|---------|---------------------|
| Ownership | `String` vs `&str`, function parameters taking ownership vs borrowing |
| Borrowing | `&state.db`, `&self`, `&req.content` |
| `Option` | `fetch_optional()` returns `Option<Row>` |
| `Result` + `?` | Every database call, HTTP request, PDS operation |
| `async/await` | Every handler function, every I/O operation |
| Traits | `RepoStorage` for PDS, `IntoResponse` for error types |
| `#[derive]` | Every struct (`Debug`, `Clone`, `FromRow`, `Serialize`) |
| Macros | `tracing::info!`, `serde_json::json!`, `vec![]` |
| `impl` blocks | Every struct's methods (`PostRow::create`, `PostingIdentityRow::find_by_user`) |

## Key Files to Read (In Order)

1. **`src/db/posting_identities.rs`** — Simplest model file. Shows structs, sqlx queries, Result/Option handling.
2. **`src/api/settings.rs`** — Simplest handler. Shows axum pattern, auth, JSON serialization.
3. **`src/api/posts/create.rs`** lines 42-100 — Handler signature, state extraction, error handling.
4. **`src/pds/mod.rs`** lines 570-600 — `create_record_internal()` — shows async, traits, error handling.
5. **`src/api/posts/create.rs`** lines 107-148 — Identity loading + branching — shows Option, match, unwrap_or.
