# Billing Hub (GCC) Integration Guide

> **Decision K-11 (31 Dec 2026): no checkout inside the app.** Pro licences are bought only on FathStore, Creem, Gumroad or Shopee. The app accepts a License Key, shows its status, and links to the pricing page. The `poll` checkout mode described in older versions of this guide is being removed; do not build on it.

This guide explains how **CAMark** and apps generated from it use the central **GCC licence hub**.

---

## 1. Architecture Overview

- **Single licence hub:** the app never takes a payment and never calls a payment gateway. GCC issues every key, whichever channel sold it, and manages device limits and entitlements.
- **Offline & Zero-Trust Token:** When an account is verified, GCC issues a signed Ed25519 token (compact JWS `EdDSA`). The app verifies this token locally against public keys configured in `app.toml`.
- **Offline Allowance:** Entitlements stay valid offline for up to **7 days** after the last online check.
- **One way to become Pro:** `license_key`. The buyer receives a key by email or marketplace chat and enters it in the app.

---

## 2. Configuring `app.toml`

Every app generated with `cargo xtask new-app` contains a `[billing]` section:

```toml
[billing]
enabled = true
product_code = "CACASH"                  # Must match product code registered in GCC
gcc_base_url = "https://gcc.fathforce.com/api/billing"
offline_days = 7
refresh_hours = 6
currencies = ["IDR", "USD"]

[[billing.public_keys]]
kid = "gcc-2026-10"
ed25519 = "O8+tQ5qQ/pQpP9P9p9p9P9P9p9P9P9P9p9P9P9P9P9M="
```

---

## 3. Running the Local Mock Server for Testing

During local development, you can run the mock GCC server provided by `caf-xtask`:

```bash
cargo xtask gcc-mock --port 8888
```

The mock server will:
1. Generate dev Ed25519 keys and print the public key.
2. Emulate OTP email delivery (printed to console).
3. Still handle the old checkout flows, until they are removed from the shared code.
4. Expose admin endpoints to simulate upgrades, expiry, and key rotation.
