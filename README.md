## P2P Bitcoin Telegram Bot (Rust)

Production-ready Telegram bot for P2P Bitcoin exchange with admin approval workflow.

### Requirements
- Rust 1.70+
- Docker and Docker Compose

### Configuration
Create `.env` from template:

```bash
cp .env.example .env
```

Set variables in `.env`:

```env
TELOXIDE_TOKEN=your_telegram_bot_token
ADMIN_IDS=123456789,987654321
DATABASE_URL=sqlite:./data.db
RUST_LOG=info,sqlx=warn,reqwest=warn
```

### Run locally
```bash
cargo run --release
```

### Docker
Build and run:
```bash
docker-compose build
docker-compose up
```

### Features
- Admin approval workflow
- FSM for user/admin states
- Scheduler checks payments every 5 minutes
- Blockchain.com with retry and Blockchair fallback
- SQLite via `sqlx`

### Testing
```bash
cargo test
```

### Notes
- Address validation supports P2PKH, P2SH, and Bech32.
- Amount tolerance ±5% is applied when matching outputs.
