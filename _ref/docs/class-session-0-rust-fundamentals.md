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
let x: i32 = 42;          // 32-bit signed integer (whole numbers, positive or negative)
let y: f64 = 3.14;        // 64-bit float (decimal numbers)
let b: bool = true;       // boolean (true or false)
let c: char = 'a';        // character (4 bytes, Unicode — can hold emoji, Chinese, etc.)
let s: &str = "hello";    // string slice (a borrowed reference to a string)
```

## Structs — Custom Data Types (Like Classes Without Inheritance)

A struct is a way to group related data together. Think of it like a record in a database table, or a class in Python/Java without methods.

```rust
// Define the struct — this creates a new type called `User`
struct User {
    // Each field has a name and a type
    id: uuid::Uuid,       // UUID type (from the uuid crate) — a unique identifier
    username: String,     // String type — owned, heap-allocated text
    email: String,        // String type — another owned string
}
```

**What each line does:**
- `struct User {` — starts defining a new type called `User`
- `id: uuid::Uuid,` — a field named `id` of type `uuid::Uuid`. The `uuid::Uuid` is a type from the `uuid` crate (external library). It generates unique identifiers like `d32deaf5-667a-48ff-85cf-bad69d1441a3`.
- `username: String,` — a field named `username` of type `String`. `String` is Rust's growable, owned string type (different from `&str` which is borrowed).
- `email: String,` — same as username, a field of type `String`

### Implementing methods on a struct

You add behavior to structs using `impl` blocks:

```rust
impl User {
    // This is a "constructor" — a function that creates a new User
    // `Self` refers to the type this impl is for (i.e., `User`)
    fn new(username: String, email: String) -> Self {
        // Create and return a new User instance
        User {
            id: uuid::Uuid::new_v4(),  // Generate a random UUID
            username,                   // shorthand: same as `username: username`
            email,                      // shorthand: same as `email: email`
        }
    }

    // This is a method — it takes `&self` (a reference to the User instance)
    // `&self` means: borrow this User immutably (can read, can't modify)
    fn display(&self) -> String {
        // format! works like println! but returns a String instead of printing
        // {} is a placeholder that gets replaced with the value
        format!("{} ({})", self.username, self.email)
        // Example output: "korendian (k@example.com)"
    }
}
```

**Line-by-line explanation:**
- `impl User {` — starts defining methods for the `User` type
- `fn new(username: String, email: String) -> Self {` — defines a function named `new` that:
  - Takes two parameters: `username` (a `String`) and `email` (a `String`)
  - Returns `Self` (which means `User` — `Self` is an alias for the type being implemented)
  - The `->` indicates the return type
- `User {` — creates a new `User` instance (like calling a constructor)
- `id: uuid::Uuid::new_v4(),` — calls the `new_v4()` function on the `Uuid` type to generate a random UUID
- `username,` — this is shorthand for `username: username`. When the field name and variable name are the same, you can omit the `: value` part
- `email,` — same shorthand
- `}` — closes the `User` struct literal
- `}` — closes the `new` function
- `fn display(&self) -> String {` — defines a method named `display` that:
  - Takes `&self` — a reference to the User instance (borrowed, not owned)
  - Returns a `String`
- `format!("{} ({})", self.username, self.email)` — creates a formatted string:
  - `{}` is a placeholder
  - `self.username` accesses the `username` field of this User instance
  - `self.email` accesses the `email` field
  - Example: if username is "korendian" and email is "k@example.com", output is "korendian (k@example.com)"
- `}` — closes the `display` method
- `}` — closes the `impl` block

### Using the struct

```rust
fn main() {
    // Create a new User using the constructor
    let user = User::new("korendian".into(), "k@example.com".into());
    //                                      ^^^^^
    //                                      .into() converts &str to String

    // Call the display method
    println!("{}", user.display());
    // Output: "korendian (k@example.com)"

    // Access fields directly
    println!("Username: {}", user.username);
    println!("ID: {}", user.id);
}
```

**Line-by-line:**
- `let user = User::new("korendian".into(), "k@example.com".into());` — creates a new User:
  - `User::new(...)` calls the `new` function on the `User` type (note the `::` syntax for associated functions)
  - `"korendian".into()` — the `.into()` method converts a string literal (`&str`) into an owned `String`. Rust requires this because `new()` expects `String`, not `&str`.
  - The result is stored in `user` (immutable by default)
- `println!("{}", user.display());` — prints the result of `display()`:
  - `user.display()` calls the `display` method on `user`
  - `println!("{}", ...)` prints the string to stdout
- `println!("Username: {}", user.username);` — accesses the `username` field directly using dot notation

## Enums — Tagged Unions (A Type That Can Be One of Several Variants)

An enum is a type that can be one of several named variants. Each variant can optionally hold data.

```rust
// Define an enum with two variants
enum IdentityType {
    Bytescape,              // Variant 1: no data attached
    Linked(uuid::Uuid),     // Variant 2: holds a UUID (the linked account's ID)
}
```

**Line-by-line:**
- `enum IdentityType {` — starts defining a new enum type called `IdentityType`
- `Bytescape,` — a variant that carries no data. Just the name.
- `Linked(uuid::Uuid),` — a variant that carries a `uuid::Uuid` value. When you create a `Linked` variant, you must provide a UUID.
- `}` — closes the enum definition

### Using enums with `match`

The `match` statement lets you handle each variant:

```rust
fn describe_identity(identity: &IdentityType) {
    match identity {
        // Pattern: if identity is Bytescape, run this code
        IdentityType::Bytescape => {
            println!("Using Bytescape identity");
        }
        // Pattern: if identity is Linked(id), extract the UUID into `id`
        IdentityType::Linked(id) => {
            println!("Using linked account {}", id);
            // `id` is now a uuid::Uuid that we can use
        }
    }
}
```

**Line-by-line:**
- `match identity {` — start a match expression on `identity`
- `IdentityType::Bytescape => {` — if `identity` is the `Bytescape` variant, execute the code after `=>`
- `println!("Using Bytescape identity");` — print a message
- `}` — closes the Bytescape arm
- `IdentityType::Linked(id) => {` — if `identity` is the `Linked` variant, extract the UUID into a variable called `id` and execute the code after `=>`
- `println!("Using linked account {}", id);` — print the UUID
- `}` — closes the Linked arm
- `}` — closes the match expression

### Creating enum values

```rust
// Bytescape variant (no data)
let identity1 = IdentityType::Bytescape;

// Linked variant (with a UUID)
let some_uuid = uuid::Uuid::new_v4();
let identity2 = IdentityType::Linked(some_uuid);
```

## Option — Handling "Might Not Exist"

Rust has no `null`. Instead, `Option<T>` is an enum that represents either a value or nothing:

```rust
// This is how Option is defined in the standard library:
enum Option<T> {
    Some(T),   // value exists (T is a generic type — can be any type)
    None,      // value doesn't exist
}
```

### Example: looking up a user that might not exist

```rust
fn find_user(username: &str) -> Option<User> {
    // Simulate a database lookup
    if username == "korendian" {
        Some(User::new("korendian".into(), "k@example.com".into()))
        //    ^^^^ wraps the User in Some() to indicate "found"
    } else {
        None  // user not found
    }
}

fn main() {
    let maybe_user = find_user("korendian");

    // Method 1: match to handle both cases
    match maybe_user {
        Some(user) => println!("Found: {}", user.username),
        None => println!("User not found"),
    }

    // Method 2: .unwrap() to get the value (PANICS if None — use with caution)
    let user = maybe_user.unwrap();  // crashes the program if None

    // Method 3: .unwrap_or() to provide a default
    let user = maybe_user.unwrap_or(default_user);  // uses default_user if None

    // Method 4: if let — shorthand when you only care about Some
    if let Some(user) = maybe_user {
        println!("Found: {}", user.username);
    }
    // Does nothing if None (no else branch needed)
}
```

**Line-by-line:**
- `fn find_user(username: &str) -> Option<User> {` — function returns `Option<User>` — either a User or None
- `Some(User::new(...))` — wraps the User in `Some()` to indicate "found a user"
- `None` — returns None to indicate "no user found"
- `match maybe_user {` — start matching on the Option
- `Some(user) => ...` — if Some, extract the User into `user`
- `None => ...` — if None, run this code
- `maybe_user.unwrap()` — gets the inner value, panics if None
- `if let Some(user) = maybe_user {` — shorthand: "if it's Some, extract into user"

## Result — Handling "Might Fail"

`Result<T, E>` is like Option but with error information:

```rust
// This is how Result is defined in the standard library:
enum Result<T, E> {
    Ok(T),    // success with value T
    Err(E),   // failure with error E
}
```

### Example: dividing two numbers (might fail if dividing by zero)

```rust
fn divide(a: f64, b: f64) -> Result<f64, String> {
    //                      ^^^^^^^^^^^^^^^^^ return type: Result<f64, String>
    //                                         Ok(f64) on success, Err(String) on failure
    if b == 0.0 {
        Err("Division by zero".into())
        //  ^^^ creates an error with message "Division by zero"
        //      .into() converts &str to String
    } else {
        Ok(a / b)
        // ^^ wraps the result in Ok() to indicate success
    }
}

fn main() {
    let result = divide(10.0, 3.0);

    match result {
        Ok(value) => println!("Result: {}", value),  // prints "Result: 3.333..."
        Err(e) => println!("Error: {}", e),           // prints error message
    }
}
```

**Line-by-line:**
- `fn divide(a: f64, b: f64) -> Result<f64, String> {` — returns a Result:
  - `f64` is the success type (the division result)
  - `String` is the error type (error message)
- `Err("Division by zero".into())` — creates an error result with a message
- `Ok(a / b)` — creates a success result with the division result
- `match result {` — handle both cases
- `Ok(value) => ...` — if success, extract the value
- `Err(e) => ...` — if error, extract the error message

## The `?` Operator — Error Propagation (Used Everywhere)

The `?` operator is syntactic sugar for "if this fails, return the error early". It's the most common pattern in our codebase.

### Without `?` (verbose):

```rust
fn get_user_email(db: &PgPool, user_id: uuid::Uuid) -> Result<String, sqlx::Error> {
    let result = sqlx::query_as::<_, (String,)>(
        //                   ^^^^^^^^^^^^^^^^^^^^
        //                   This is a "turbofish" — it tells the compiler
        //                   what type to deserialize the row into
        //                   (String,) means a tuple with one String column
        "SELECT email FROM users WHERE id = $1"
        //                              ^^^^^ $1 is a parameter placeholder
    )
    .bind(user_id)
    //  ^^^^^^^^^ binds user_id to $1 in the query
    .fetch_optional(db)
    //  ^^^^^^^^^^^^^^^^ execute the query, return Option<Row>
    .await;  // .await makes this async (non-blocking)

    // Handle the Result manually
    let row = match result {
        Ok(row) => row,              // success — continue with the row
        Err(e) => return Err(e),     // error — return early with the error
    };

    // Handle the Option manually
    match row {
        Some((email,)) => Ok(email),  // found — return the email
        None => Err(sqlx::Error::RowNotFound),  // not found — return error
    }
}
```

### With `?` (clean):

```rust
fn get_user_email(db: &PgPool, user_id: uuid::Uuid) -> Result<String, sqlx::Error> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT email FROM users WHERE id = $1"
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?;  // <-- the ? does the error handling automatically
    //         if this returns Err, the function returns Err immediately
    //         if this returns Ok, execution continues with the Ok value

    match row {
        Some((email,)) => Ok(email),
        None => Err(sqlx::Error::RowNotFound),
    }
}
```

**The `?` does this automatically:**
1. If the expression is `Ok(value)` → unwrap and continue with `value`
2. If the expression is `Err(e)` → return `Err(e)` from the enclosing function immediately

This is why you see `?` on almost every line in our codebase — it's the cleanest way to handle errors.

## Async/Await — Non-blocking Operations

Rust uses `async/await` for non-blocking I/O (like database queries, HTTP requests):

```rust
// An async function returns a Future, not the value directly
async fn get_user(db: &PgPool, id: uuid::Uuid) -> Result<User, sqlx::Error> {
    let user = sqlx::query_as::<_, User>(
        "SELECT * FROM users WHERE id = $1"
    )
    .bind(id)
    .fetch_one(db)  // returns a Future<Result<User, sqlx::Error>>
    .await?;         // .await resolves the Future, ? handles errors

    Ok(user)
}
```

### How it works:

1. `async fn` returns a `Future` (a value that represents "work to be done later")
2. `.await` tells Rust: "run this, and while it's waiting (e.g., for DB response), let other tasks run"
3. The `tokio` runtime manages these tasks — it's like a scheduler that runs many async tasks on a few OS threads

### In our codebase:

```rust
// Every handler is async
async fn create_post_handler(
    State(state): State<AppState>,          // shared app state (DB pool, config)
    Extension(user_id): Extension<uuid::Uuid>,  // extracted from JWT token by auth middleware
    Json(req): Json<CreatePostRequest>,     // JSON body deserialized into CreatePostRequest
) -> Result<Json<serde_json::Value>, AppError> {
    // Every database call is async + awaited
    let post = db::posts::PostRow::create(&state.db, user_id, &req.content, visibility)
        .await                              // wait for DB response
        .map_err(AppError::Database)?;      // convert sqlx::Error to AppError, then ? to propagate

    // HTTP requests are also async + awaited
    let http_response = http.get(&url).send().await?;

    // Return success response
    Ok(Json(serde_json::json!({ "post": post })))
}
```

**Line-by-line:**
- `async fn create_post_handler(` — async function (returns a Future)
- `State(state): State<AppState>,` — Axum extracts the shared `AppState` (contains DB pool, config)
- `Extension(user_id): Extension<uuid::Uuid>,` — Axum extracts `user_id` from the auth middleware (set by JWT validation)
- `Json(req): Json<CreatePostRequest>,` — Axum deserializes the JSON request body into a `CreatePostRequest` struct
- `) -> Result<Json<serde_json::Value>, AppError> {` — returns either a JSON response or an error
- `db::posts::PostRow::create(...)` — calls the `create` function from the `db::posts` module
- `.await` — wait for the database to respond
- `.map_err(AppError::Database)?` — if the DB call fails, convert the sqlx error to our AppError type, then `?` returns early with that error
- `http.get(&url).send().await?` — send an HTTP GET request, wait for response, propagate errors
- `Ok(Json(serde_json::json!({ "post": post })))` — return a JSON response

## Traits — Rust's Interfaces

Traits define shared behavior — like interfaces in Java/TypeScript, or protocols in Swift:

```rust
// Define a trait (interface)
trait Display {
    fn display(&self) -> String;
    //  ^^^^^^^^ any type implementing this trait must have this method
}

// Implement the trait for a specific type
struct User {
    username: String,
}

impl Display for User {
    //         ^^^^^^^^ "I'm implementing Display for the User type"
    fn display(&self) -> String {
        format!("@{}", self.username)
        // Example: "@korendian"
    }
}

// Use the trait as a constraint
fn print_it(item: &impl Display) {
    //                ^^^^^^^^^^^ item must implement the Display trait
    println!("{}", item.display());
}

fn main() {
    let user = User { username: "korendian".into() };
    print_it(&user);  // prints "@korendian"
}
```

**Line-by-line:**
- `trait Display {` — defines a trait named `Display`
- `fn display(&self) -> String;` — any type implementing Display must have a `display` method that takes `&self` and returns `String`
- `impl Display for User {` — implement the Display trait for the User type
- `fn display(&self) -> String {` — the actual implementation
- `format!("@{}", self.username)` — returns "@korendian"
- `fn print_it(item: &impl Display) {` — function that accepts anything implementing Display
- `item.display()` — calls the display method (works because item implements Display)

### In our codebase:

The `RepoStorage` trait from rsky-repo defines the interface for storing PDS data:

```rust
// From the rsky-repo crate (external library)
pub trait RepoStorage {
    async fn get_blocks(&self, cids: Vec<Cid>) -> Result<Vec<(Cid, Vec<u8>)>>;
    async fn put_blocks(&self, blocks: Vec<(Cid, Vec<u8>)>) -> Result<()>;
    async fn get_root(&self, did: &str) -> Result<Option<Cid>>;
    async fn put_root(&self, did: &str, root: Cid) -> Result<()>;
}
```

**What this means:**
- Any type that wants to be a "repo storage" must implement these 4 methods
- `get_blocks` — fetch IPLD blocks by their CIDs
- `put_blocks` — store IPLD blocks
- `get_root` — get the MST root for a DID
- `put_root` — set the MST root for a DID

Our implementation (`SqlxPostgresStorage`) implements this trait using PostgreSQL:

```rust
impl RepoStorage for SqlxPostgresStorage {
    async fn get_blocks(&self, cids: Vec<Cid>) -> Result<Vec<(Cid, Vec<u8>)>> {
        // Query the pds_ipld_blocks table in PostgreSQL
        // Return the blocks
    }
    // ... other methods
}
```

## Lifetimes — References Must Be Valid

Lifetimes ensure references don't outlive the data they point to. The compiler usually figures this out automatically, but sometimes you need to help:

```rust
// 'a means: the returned reference lives as long as both inputs
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}
```

**What `'a` means:**
- `'a` is a lifetime parameter — it says "these references all live at least as long as `'a`"
- The returned `&'a str` is valid as long as both `x` and `y` are valid
- This prevents returning a reference to data that's already been freed

In practice, you'll rarely see explicit lifetime annotations in our codebase — the compiler infers them automatically.

## Macros — Code That Writes Code

Macros look like function calls but with `!`. They expand at compile time into different code:

```rust
println!("Hello {}", name);           // macro — expands into code that writes to stdout
vec![1, 2, 3];                         // macro — expands into code that creates a Vec
serde_json::json!({"key": "value"});  // macro — expands into code that builds a JSON Value

// Our codebase uses:
tracing::info!("PDS createRecord: {}", uri);  // logging macro
```

### `#[derive]` macro — auto-implementing traits:

```rust
#[derive(Debug, Clone, sqlx::FromRow)]  // auto-generates trait implementations
struct User {
    id: uuid::Uuid,
    username: String,
}
```

**What each derive does:**
- `Debug` — allows `println!("{:?}", user)` for debugging
- `Clone` — allows `let user2 = user.clone()` to make a copy
- `sqlx::FromRow` — allows sqlx to deserialize a database row into this struct

## Cargo — The Package Manager

`Cargo.toml` declares your project's dependencies:

```toml
[dependencies]
axum = "0.7"           # web framework (HTTP server, routing, middleware)
sqlx = { version = "0.8", features = ["runtime-tokio", "postgres"] }
#      ^^^^^^^^^^^^^^^^ version number
#                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
#                       features: enable specific functionality
#                       "runtime-tokio" = use tokio async runtime
#                       "postgres" = PostgreSQL driver
tokio = { version = "1", features = ["full"] }  # async runtime
serde = { version = "1", features = ["derive"] } # JSON serialization
uuid = { version = "1", features = ["v4"] }      # UUID generation (v4 = random)
```

`cargo build` downloads and compiles these dependencies. `Cargo.lock` pins exact versions so builds are reproducible.

## How This Maps to Our Codebase

| Concept | Where you'll see it | Example |
|---------|---------------------|---------|
| Ownership | Function parameters taking `String` vs `&String` | `fn new(username: String)` takes ownership |
| Borrowing | `&state.db`, `&self`, `&req.content` | Borrowing without taking ownership |
| `Option` | `fetch_optional()` returns `Option<Row>` | Row might not exist |
| `Result` + `?` | Every database call, HTTP request | Error propagation |
| `async/await` | Every handler function, every I/O operation | Non-blocking DB/HTTP calls |
| Traits | `RepoStorage` for PDS, `Display` for formatting | Interface definitions |
| `#[derive]` | Every struct | Auto-generate trait impls |
| Macros | `tracing::info!`, `serde_json::json!`, `vec![]` | Code generation |

## Key Files to Read (In Order)

1. **`src/db/posting_identities.rs`** — Simplest model file. Shows structs, sqlx queries, Result/Option handling.
2. **`src/api/settings.rs`** — Simplest handler. Shows axum pattern, auth, JSON serialization.
3. **`src/api/posts/create.rs`** lines 42-100 — Handler signature, state extraction, error handling.
4. **`src/pds/mod.rs`** lines 570-600 — `create_record_internal()` — shows async, traits, error handling.
5. **`src/api/posts/create.rs`** lines 107-148 — Identity loading + branching — shows Option, match, unwrap_or.
