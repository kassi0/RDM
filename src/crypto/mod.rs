use crate::config::write_private_atomic;
use crate::model::Vault;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{anyhow, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use uuid::Uuid;
use zeroize::Zeroizing;

pub const ENVELOPE_VERSION: u32 = 1;
pub const DEFAULT_M_COST: u32 = 65_536; // 64 MiB
pub const DEFAULT_T_COST: u32 = 3;
pub const DEFAULT_P_COST: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultEnvelope {
    pub version: u32,
    pub kdf: String,
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub vault_id: Uuid,
    pub revision: u64,
    pub updated_at: DateTime<Utc>,
}

impl VaultEnvelope {
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("Falha ao ler cofre em {}", path.display()))?;
        let env: Self = serde_json::from_str(&raw)
            .with_context(|| format!("Formato inválido de cofre em {}", path.display()))?;
        Ok(env)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        write_private_atomic(path, json.as_bytes())
    }
}

pub fn derive_key(
    password: &str,
    salt: &[u8],
    m_cost: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<Zeroizing<[u8; 32]>> {
    let params = Params::new(m_cost, t_cost, p_cost, Some(32))
        .map_err(|e| anyhow!("Parâmetros Argon2 inválidos: {e}"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|e| anyhow!("Falha na derivação da chave Argon2id: {e}"))?;
    Ok(key)
}

fn aad_bytes(version: u32, vault_id: Uuid, revision: u64, updated_at: DateTime<Utc>) -> Vec<u8> {
    format!("rust-rdm:v{}:{}:{}:{}", version, vault_id, revision, updated_at.to_rfc3339())
        .into_bytes()
}

#[derive(Debug, Clone)]
pub struct DerivedVaultKey {
    pub key: Zeroizing<[u8; 32]>,
    pub salt: [u8; 16],
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl DerivedVaultKey {
    pub fn derive_new(master_password: &str) -> Result<Self> {
        if master_password.is_empty() {
            return Err(anyhow!("A senha mestra não pode estar vazia"));
        }
        let mut salt = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        let key = derive_key(
            master_password,
            &salt,
            DEFAULT_M_COST,
            DEFAULT_T_COST,
            DEFAULT_P_COST,
        )?;
        Ok(Self {
            key,
            salt,
            m_cost: DEFAULT_M_COST,
            t_cost: DEFAULT_T_COST,
            p_cost: DEFAULT_P_COST,
        })
    }

    pub fn derive_for_envelope(envelope: &VaultEnvelope, master_password: &str) -> Result<Self> {
        if envelope.version != ENVELOPE_VERSION {
            return Err(anyhow!(
                "Versão de cofre não suportada: {}",
                envelope.version
            ));
        }
        if envelope.kdf != "argon2id" {
            return Err(anyhow!("KDF não suportado: {}", envelope.kdf));
        }
        let salt_vec = B64
            .decode(&envelope.salt_b64)
            .context("Salt base64 inválido")?;
        let salt: [u8; 16] = salt_vec
            .try_into()
            .map_err(|_| anyhow!("Tamanho de salt inválido"))?;
        let key = derive_key(
            master_password,
            &salt,
            envelope.m_cost,
            envelope.t_cost,
            envelope.p_cost,
        )?;
        Ok(Self {
            key,
            salt,
            m_cost: envelope.m_cost,
            t_cost: envelope.t_cost,
            p_cost: envelope.p_cost,
        })
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn encrypt_vault(vault: &Vault, master_password: &str) -> Result<VaultEnvelope> {
    let dk = DerivedVaultKey::derive_new(master_password)?;
    encrypt_vault_with_key(vault, &dk)
}

pub fn encrypt_vault_with_key(vault: &Vault, dk: &DerivedVaultKey) -> Result<VaultEnvelope> {
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let cipher = Aes256Gcm::new_from_slice(&*dk.key)
        .map_err(|e| anyhow!("Falha ao inicializar AES-256-GCM: {e}"))?;
    let plaintext = Zeroizing::new(serde_json::to_vec(vault)?);
    let aad = aad_bytes(ENVELOPE_VERSION, vault.vault_id, vault.revision, vault.updated_at);

    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: plaintext.as_slice(),
                aad: &aad,
            },
        )
        .map_err(|e| anyhow!("Falha ao criptografar cofre: {e}"))?;

    Ok(VaultEnvelope {
        version: ENVELOPE_VERSION,
        kdf: "argon2id".to_string(),
        m_cost: dk.m_cost,
        t_cost: dk.t_cost,
        p_cost: dk.p_cost,
        salt_b64: B64.encode(dk.salt),
        nonce_b64: B64.encode(nonce_bytes),
        ciphertext_b64: B64.encode(ciphertext),
        vault_id: vault.vault_id,
        revision: vault.revision,
        updated_at: vault.updated_at,
    })
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn decrypt_vault(envelope: &VaultEnvelope, master_password: &str) -> Result<Vault> {
    let (vault, _) = decrypt_vault_and_key(envelope, master_password)?;
    Ok(vault)
}

pub fn decrypt_vault_and_key(
    envelope: &VaultEnvelope,
    master_password: &str,
) -> Result<(Vault, DerivedVaultKey)> {
    let dk = DerivedVaultKey::derive_for_envelope(envelope, master_password)?;
    let vault = decrypt_vault_with_key(envelope, &dk)?;
    Ok((vault, dk))
}

pub fn decrypt_vault_with_key(envelope: &VaultEnvelope, dk: &DerivedVaultKey) -> Result<Vault> {
    if envelope.version != ENVELOPE_VERSION {
        return Err(anyhow!(
            "Versão de cofre não suportada: {}",
            envelope.version
        ));
    }
    if envelope.kdf != "argon2id" {
        return Err(anyhow!("KDF não suportado: {}", envelope.kdf));
    }

    let nonce_bytes = B64
        .decode(&envelope.nonce_b64)
        .context("Nonce base64 inválido")?;
    if nonce_bytes.len() != 12 {
        return Err(anyhow!("Tamanho de nonce inválido"));
    }
    let ciphertext = B64
        .decode(&envelope.ciphertext_b64)
        .context("Ciphertext base64 inválido")?;

    let cipher = Aes256Gcm::new_from_slice(&*dk.key)
        .map_err(|e| anyhow!("Falha ao inicializar AES-256-GCM: {e}"))?;
    let aad = aad_bytes(
        envelope.version,
        envelope.vault_id,
        envelope.revision,
        envelope.updated_at,
    );

    let plaintext = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| anyhow!("Senha mestra incorreta ou cofre corrompido"))?,
    );

    let vault: Vault = serde_json::from_slice(&plaintext)
        .context("Falha ao desserializar cofre descriptografado")?;
    Ok(vault)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ConnectionEntry, Protocol};

    #[test]
    fn roundtrip_encrypt_decrypt() {
        let mut vault = Vault::new();
        let mut conn = ConnectionEntry::new(Protocol::Ssh, "Prod DB", "192.168.10.5");
        conn.username = "admin".into();
        conn.password = "SuperSecret#123".into();
        vault.upsert_connection(conn);

        let env = encrypt_vault(&vault, "minha-senha-mestra-segura").unwrap();
        let dec = decrypt_vault(&env, "minha-senha-mestra-segura").unwrap();

        assert_eq!(dec.vault_id, vault.vault_id);
        assert_eq!(dec.revision, vault.revision);
        assert_eq!(dec.connections.len(), 1);
        assert_eq!(dec.connections[0].password, "SuperSecret#123");
    }

    #[test]
    fn wrong_password_fails() {
        let vault = Vault::new();
        let env = encrypt_vault(&vault, "senha-correta-123").unwrap();
        let res = decrypt_vault(&env, "senha-errada-123");
        assert!(res.is_err());
    }

    #[test]
    fn tampered_aad_fails() {
        let vault = Vault::new();
        let mut env = encrypt_vault(&vault, "senha-correta-123").unwrap();
        env.revision += 1;
        let res = decrypt_vault(&env, "senha-correta-123");
        assert!(res.is_err());
    }

    #[test]
    fn tampered_ciphertext_fails() {
        let vault = Vault::new();
        let mut env = encrypt_vault(&vault, "senha-correta-123").unwrap();
        let mut raw = B64.decode(&env.ciphertext_b64).unwrap();
        raw[0] ^= 0xFF;
        env.ciphertext_b64 = B64.encode(raw);
        assert!(decrypt_vault(&env, "senha-correta-123").is_err());
    }

    #[test]
    fn unique_salt_and_nonce_per_encryption() {
        let vault = Vault::new();
        let env1 = encrypt_vault(&vault, "mesma-senha-123").unwrap();
        let env2 = encrypt_vault(&vault, "mesma-senha-123").unwrap();
        assert_ne!(env1.salt_b64, env2.salt_b64);
        assert_ne!(env1.nonce_b64, env2.nonce_b64);
        assert_ne!(env1.ciphertext_b64, env2.ciphertext_b64);
    }

    #[test]
    fn cached_key_encrypt_decrypt_fast_roundtrip() {
        let mut vault = Vault::new();
        vault.upsert_connection(ConnectionEntry::new(Protocol::Ssh, "Fast", "10.0.0.1"));
        let dk = DerivedVaultKey::derive_new("senha-rapida-123").unwrap();

        let env1 = encrypt_vault_with_key(&vault, &dk).unwrap();
        vault.upsert_connection(ConnectionEntry::new(Protocol::Rdp, "Fast2", "10.0.0.2"));
        let env2 = encrypt_vault_with_key(&vault, &dk).unwrap();

        assert_ne!(env1.nonce_b64, env2.nonce_b64);
        assert_eq!(env1.salt_b64, env2.salt_b64);

        let dec1 = decrypt_vault_with_key(&env1, &dk).unwrap();
        let dec2 = decrypt_vault(&env2, "senha-rapida-123").unwrap();
        assert_eq!(dec1.connections.len(), 1);
        assert_eq!(dec2.connections.len(), 2);
    }
}
