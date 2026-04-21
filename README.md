
# clevo-fan-daemon

Rust rewrite of the fan controller for Clevo laptops (right now only tested on the p650rs-g variant)

## Installation

1. **Clone the repository:**
    ```bash
    git clone https://github.com/foxxy-yonah/clevo-fan-rust.git
    cd clevo-fan-rust/clevo-fan-daemon
    ```

2. **Build the project:**
    ```bash
    cargo build --release
    ```

## Requirements

- Rust 1.56+
- Linux kernel with EC access support (Fedora is only supported with the debug kernel, not recommended, need to work on it later)

## TODO

- [ ] Add configuration file support
- [ ] Replace the auto mode with a json-based fan curve profile
