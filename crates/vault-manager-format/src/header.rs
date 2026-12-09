#![forbid(unsafe_code)]

use getrandom::fill;
use secrecy::{ExposeSecret, SecretBox, SecretString};
use vault_crypto::{
    KdfParams, SecretKey, decrypt_aead_zeroizing, derive_kek as derive_kek_shared, encrypt_aead,
    hkdf_sha256, hmac_sha256, verify_hmac_sha256,
};
use zeroize::Zeroizing;

use crate::constants::{
    ALGORITHM_SUITE_ID, DEFAULT_M_COST_KIB, DEFAULT_P_COST, DEFAULT_T_COST, HEADER_MAC_LABEL,
    MAX_M_COST_KIB, MAX_P_COST, MAX_SLOT_COUNT, MAX_T_COST, MIN_M_COST_KIB, MIN_P_COST, MIN_T_COST,
    PVMH_MAC_LEN, PVMH_MAGIC, PVMH_MAX_LEN, PVMH_MIN_LEN, PVMH_PREAMBLE_LEN, PVMH_SLOT_LEN,
    PVMH_VERSION, SLOT_KDF_ARGON2ID, SLOT_KDF_HKDF_SHA256, SLOT_TYPE_PASSWORD, SLOT_TYPE_RECOVERY,
    SLOT_WRAP_AAD_PREFIX, VMK_LEN, WRAPPED_VMK_LEN,
};
use crate::error::FormatError;
use crate::recovery::RecoveryCode;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CredentialSlot {
    pub slot_type: u8,
    pub kdf_id: u8,
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt: [u8; 16],
    pub wrap_nonce: [u8; 24],
    pub wrapped_vmk: [u8; WRAPPED_VMK_LEN],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultHeader {
    pub generation: u64,
    pub vault_id: [u8; 16],
    pub slots: Vec<CredentialSlot>,
    pub header_mac: [u8; PVMH_MAC_LEN],
}

impl VaultHeader {
    pub fn new_with_password(
        vmk: &[u8; VMK_LEN],
        password: &str,
        generation: u64,
        vault_id: [u8; 16],
    ) -> Result<Self, FormatError> {
        let slot = password_slot(vmk, password, 0, &vault_id)?;
        let slots = vec![slot];
        let header_mac = compute_mac(vmk, generation, &vault_id, &slots)?;
        let header = Self {
            generation,
            vault_id,
            slots,
            header_mac,
        };
        header.validate_structure()?;
        Ok(header)
    }

    pub fn rewrap_password(
        &self,
        vmk: &[u8; VMK_LEN],
        new_password: &str,
        generation: u64,
    ) -> Result<Self, FormatError> {
        self.validate_structure()?;
        let mut slots = vec![password_slot(vmk, new_password, 0, &self.vault_id)?];
        if let Some(recovery) = self.slots.get(1) {
            slots.push(recovery.clone());
        }
        let header_mac = compute_mac(vmk, generation, &self.vault_id, &slots)?;
        let header = Self {
            generation,
            vault_id: self.vault_id,
            slots,
            header_mac,
        };
        header.validate_structure()?;
        Ok(header)
    }

    pub fn with_recovery_slot(
        &self,
        vmk: &[u8; VMK_LEN],
        code: &RecoveryCode,
        generation: u64,
    ) -> Result<Self, FormatError> {
        self.validate_structure()?;
        let password = self
            .slots
            .first()
            .filter(|slot| slot.slot_type == SLOT_TYPE_PASSWORD)
            .ok_or(FormatError::UnsupportedFormat)?
            .clone();
        let recovery = recovery_slot(vmk, code, 1, &self.vault_id)?;
        let slots = vec![password, recovery];
        let header_mac = compute_mac(vmk, generation, &self.vault_id, &slots)?;
        let header = Self {
            generation,
            vault_id: self.vault_id,
            slots,
            header_mac,
        };
        header.validate_structure()?;
        Ok(header)
    }

    pub fn without_recovery_slot(
        &self,
        vmk: &[u8; VMK_LEN],
        generation: u64,
    ) -> Result<Self, FormatError> {
        self.validate_structure()?;
        let password = self
            .slots
            .first()
            .filter(|slot| slot.slot_type == SLOT_TYPE_PASSWORD)
            .ok_or(FormatError::UnsupportedFormat)?
            .clone();
        let slots = vec![password];
        let header_mac = compute_mac(vmk, generation, &self.vault_id, &slots)?;
        let header = Self {
            generation,
            vault_id: self.vault_id,
            slots,
            header_mac,
        };
        header.validate_structure()?;
        Ok(header)
    }

    pub fn has_recovery_slot(&self) -> bool {
        self.slots
            .get(1)
            .is_some_and(|slot| slot.slot_type == SLOT_TYPE_RECOVERY)
    }

    pub fn unwrap_vmk_with_password(&self, password: &str) -> Result<SecretKey, FormatError> {
        self.validate_structure()?;
        let slot = self
            .slots
            .first()
            .filter(|slot| slot.slot_type == SLOT_TYPE_PASSWORD)
            .ok_or(FormatError::UnsupportedFormat)?;
        let kek = derive_kek(
            password,
            slot.m_cost_kib,
            slot.t_cost,
            slot.p_cost,
            &slot.salt,
        )?;
        self.unwrap_slot(slot, 0, &kek)
    }

    pub fn unwrap_vmk_with_recovery(&self, code: &str) -> Result<SecretKey, FormatError> {
        self.validate_structure()?;
        let code = RecoveryCode::parse(code)?;
        let slot = self
            .slots
            .get(1)
            .filter(|slot| slot.slot_type == SLOT_TYPE_RECOVERY)
            .ok_or(FormatError::AuthenticationFailed)?;
        let kek = code.derive_kek()?;
        self.unwrap_slot(slot, 1, &kek)
    }

    pub fn verify_header_mac(&self, vmk: &[u8; VMK_LEN]) -> Result<(), FormatError> {
        let body = encode_without_mac(self.generation, &self.vault_id, &self.slots)?;
        let key = hkdf_sha256(vmk, &[0u8; 32], HEADER_MAC_LABEL)
            .map_err(|_| FormatError::CryptographicOperationFailed)?;
        verify_hmac_sha256(&key, &body, &self.header_mac).map_err(|_| FormatError::HeaderMacFailed)
    }

    pub fn encode(&self) -> Result<Vec<u8>, FormatError> {
        self.validate_structure()?;
        let mut bytes = encode_without_mac(self.generation, &self.vault_id, &self.slots)?;
        bytes.extend_from_slice(&self.header_mac);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < PVMH_MIN_LEN || bytes.len() > PVMH_MAX_LEN {
            return Err(FormatError::Malformed("invalid PVMH length"));
        }
        if take::<4>(bytes, 0)? != *PVMH_MAGIC {
            return Err(FormatError::Malformed("invalid PVMH magic"));
        }
        if read_u16(bytes, 4)? != PVMH_VERSION || read_u16(bytes, 6)? != ALGORITHM_SUITE_ID {
            return Err(FormatError::UnsupportedFormat);
        }
        let generation = read_u64(bytes, 8)?;
        let vault_id = take::<16>(bytes, 16)?;
        let slot_count = usize::from(
            *bytes
                .get(32)
                .ok_or(FormatError::Malformed("truncated PVMH"))?,
        );
        let reserved = *bytes
            .get(33)
            .ok_or(FormatError::Malformed("truncated PVMH"))?;
        if reserved != 0 {
            return Err(FormatError::Malformed("PVMH reserved must be zero"));
        }
        if !(1..=MAX_SLOT_COUNT).contains(&slot_count) {
            return Err(FormatError::Malformed("invalid PVMH slot count"));
        }
        let expected = PVMH_PREAMBLE_LEN
            .checked_add(slot_count * PVMH_SLOT_LEN)
            .and_then(|value| value.checked_add(PVMH_MAC_LEN))
            .ok_or(FormatError::Malformed("PVMH length overflow"))?;
        if bytes.len() != expected {
            return Err(FormatError::Malformed("PVMH length mismatch"));
        }
        let mut slots = Vec::with_capacity(slot_count);
        let mut offset = PVMH_PREAMBLE_LEN;
        for _ in 0..slot_count {
            slots.push(decode_slot(bytes, offset)?);
            offset += PVMH_SLOT_LEN;
        }
        let header_mac = take::<PVMH_MAC_LEN>(bytes, offset)?;
        let header = Self {
            generation,
            vault_id,
            slots,
            header_mac,
        };
        header.validate_structure()?;
        Ok(header)
    }

    fn validate_structure(&self) -> Result<(), FormatError> {
        if self.slots.is_empty() || self.slots.len() > MAX_SLOT_COUNT {
            return Err(FormatError::Malformed("invalid PVMH slot count"));
        }
        let password = &self.slots[0];
        if password.slot_type != SLOT_TYPE_PASSWORD || password.kdf_id != SLOT_KDF_ARGON2ID {
            return Err(FormatError::Malformed("first PVMH slot must be password"));
        }
        validate_kdf_parameters(password.m_cost_kib, password.t_cost, password.p_cost)?;
        if let Some(recovery) = self.slots.get(1)
            && (recovery.slot_type != SLOT_TYPE_RECOVERY
                || recovery.kdf_id != SLOT_KDF_HKDF_SHA256
                || recovery.m_cost_kib != 0
                || recovery.t_cost != 0
                || recovery.p_cost != 0
                || recovery.salt != [0u8; 16])
        {
            return Err(FormatError::Malformed("invalid recovery slot"));
        }
        if self.generation == 0 {
            return Err(FormatError::Malformed("PVMH generation must be positive"));
        }
        Ok(())
    }

    fn unwrap_slot(
        &self,
        slot: &CredentialSlot,
        index: u8,
        kek: &SecretKey,
    ) -> Result<SecretKey, FormatError> {
        let aad = slot_aad(&self.vault_id, index, slot)?;
        let plaintext = decrypt_aead_zeroizing(
            kek.expose_secret(),
            &slot.wrap_nonce,
            &aad,
            &slot.wrapped_vmk,
        )
        .map_err(|_| FormatError::AuthenticationFailed)?;
        if plaintext.len() != VMK_LEN {
            return Err(FormatError::AuthenticationFailed);
        }
        let mut vmk = Zeroizing::new([0; VMK_LEN]);
        vmk.copy_from_slice(&plaintext);
        self.verify_header_mac(&vmk)?;
        Ok(SecretBox::new(Box::new(vmk)))
    }
}

pub(crate) fn validate_kdf_parameters(
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<(), FormatError> {
    if !(MIN_M_COST_KIB..=MAX_M_COST_KIB).contains(&m_cost_kib)
        || !(MIN_T_COST..=MAX_T_COST).contains(&t_cost)
        || !(MIN_P_COST..=MAX_P_COST).contains(&p_cost)
        || u64::from(m_cost_kib) < 8 * u64::from(p_cost)
    {
        Err(FormatError::UnsupportedKdfParameters)
    } else {
        Ok(())
    }
}

fn password_slot(
    vmk: &[u8; VMK_LEN],
    password: &str,
    index: u8,
    vault_id: &[u8; 16],
) -> Result<CredentialSlot, FormatError> {
    let salt = random_array::<16>()?;
    let wrap_nonce = random_array::<24>()?;
    let kek = derive_kek(
        password,
        DEFAULT_M_COST_KIB,
        DEFAULT_T_COST,
        DEFAULT_P_COST,
        &salt,
    )?;
    let mut slot = CredentialSlot {
        slot_type: SLOT_TYPE_PASSWORD,
        kdf_id: SLOT_KDF_ARGON2ID,
        m_cost_kib: DEFAULT_M_COST_KIB,
        t_cost: DEFAULT_T_COST,
        p_cost: DEFAULT_P_COST,
        salt,
        wrap_nonce,
        wrapped_vmk: [0; WRAPPED_VMK_LEN],
    };
    let aad = slot_aad(vault_id, index, &slot)?;
    let wrapped = encrypt_aead(kek.expose_secret(), &wrap_nonce, &aad, vmk)
        .map_err(|_| FormatError::CryptographicOperationFailed)?;
    if wrapped.len() != WRAPPED_VMK_LEN {
        return Err(FormatError::CryptographicOperationFailed);
    }
    slot.wrapped_vmk.copy_from_slice(&wrapped);
    Ok(slot)
}

fn recovery_slot(
    vmk: &[u8; VMK_LEN],
    code: &RecoveryCode,
    index: u8,
    vault_id: &[u8; 16],
) -> Result<CredentialSlot, FormatError> {
    let wrap_nonce = random_array::<24>()?;
    let kek = code.derive_kek()?;
    let mut slot = CredentialSlot {
        slot_type: SLOT_TYPE_RECOVERY,
        kdf_id: SLOT_KDF_HKDF_SHA256,
        m_cost_kib: 0,
        t_cost: 0,
        p_cost: 0,
        salt: [0; 16],
        wrap_nonce,
        wrapped_vmk: [0; WRAPPED_VMK_LEN],
    };
    let aad = slot_aad(vault_id, index, &slot)?;
    let wrapped = encrypt_aead(kek.expose_secret(), &wrap_nonce, &aad, vmk)
        .map_err(|_| FormatError::CryptographicOperationFailed)?;
    if wrapped.len() != WRAPPED_VMK_LEN {
        return Err(FormatError::CryptographicOperationFailed);
    }
    slot.wrapped_vmk.copy_from_slice(&wrapped);
    Ok(slot)
}

fn slot_aad(vault_id: &[u8; 16], index: u8, slot: &CredentialSlot) -> Result<Vec<u8>, FormatError> {
    let mut aad = Vec::new();
    aad.try_reserve_exact(
        SLOT_WRAP_AAD_PREFIX.len() + 4 + 2 + 2 + 16 + 1 + 1 + 1 + 1 + 4 + 4 + 4 + 16 + 24,
    )
    .map_err(|_| FormatError::ResourceExhausted)?;
    aad.extend_from_slice(SLOT_WRAP_AAD_PREFIX);
    aad.extend_from_slice(PVMH_MAGIC);
    aad.extend_from_slice(&PVMH_VERSION.to_le_bytes());
    aad.extend_from_slice(&ALGORITHM_SUITE_ID.to_le_bytes());
    aad.extend_from_slice(vault_id);
    aad.push(0);
    aad.push(index);
    aad.push(slot.slot_type);
    aad.push(slot.kdf_id);
    aad.extend_from_slice(&slot.m_cost_kib.to_le_bytes());
    aad.extend_from_slice(&slot.t_cost.to_le_bytes());
    aad.extend_from_slice(&slot.p_cost.to_le_bytes());
    aad.extend_from_slice(&slot.salt);
    aad.extend_from_slice(&slot.wrap_nonce);
    Ok(aad)
}

fn compute_mac(
    vmk: &[u8; VMK_LEN],
    generation: u64,
    vault_id: &[u8; 16],
    slots: &[CredentialSlot],
) -> Result<[u8; PVMH_MAC_LEN], FormatError> {
    let body = encode_without_mac(generation, vault_id, slots)?;
    let key = hkdf_sha256(vmk, &[0u8; 32], HEADER_MAC_LABEL)
        .map_err(|_| FormatError::CryptographicOperationFailed)?;
    hmac_sha256(&key, &body).map_err(|_| FormatError::CryptographicOperationFailed)
}

fn encode_without_mac(
    generation: u64,
    vault_id: &[u8; 16],
    slots: &[CredentialSlot],
) -> Result<Vec<u8>, FormatError> {
    if slots.is_empty() || slots.len() > MAX_SLOT_COUNT {
        return Err(FormatError::Malformed("invalid PVMH slot count"));
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(PVMH_MAX_LEN)
        .map_err(|_| FormatError::ResourceExhausted)?;
    bytes.extend_from_slice(PVMH_MAGIC);
    bytes.extend_from_slice(&PVMH_VERSION.to_le_bytes());
    bytes.extend_from_slice(&ALGORITHM_SUITE_ID.to_le_bytes());
    bytes.extend_from_slice(&generation.to_le_bytes());
    bytes.extend_from_slice(vault_id);
    bytes.push(slots.len() as u8);
    bytes.push(0);
    for slot in slots {
        bytes.push(slot.slot_type);
        bytes.push(slot.kdf_id);
        bytes.extend_from_slice(&slot.m_cost_kib.to_le_bytes());
        bytes.extend_from_slice(&slot.t_cost.to_le_bytes());
        bytes.extend_from_slice(&slot.p_cost.to_le_bytes());
        bytes.extend_from_slice(&slot.salt);
        bytes.extend_from_slice(&slot.wrap_nonce);
        bytes.extend_from_slice(&slot.wrapped_vmk);
    }
    Ok(bytes)
}

fn decode_slot(bytes: &[u8], offset: usize) -> Result<CredentialSlot, FormatError> {
    Ok(CredentialSlot {
        slot_type: *bytes
            .get(offset)
            .ok_or(FormatError::Malformed("truncated PVMH slot"))?,
        kdf_id: *bytes
            .get(offset + 1)
            .ok_or(FormatError::Malformed("truncated PVMH slot"))?,
        m_cost_kib: read_u32(bytes, offset + 2)?,
        t_cost: read_u32(bytes, offset + 6)?,
        p_cost: read_u32(bytes, offset + 10)?,
        salt: take::<16>(bytes, offset + 14)?,
        wrap_nonce: take::<24>(bytes, offset + 30)?,
        wrapped_vmk: take::<WRAPPED_VMK_LEN>(bytes, offset + 54)?,
    })
}

fn derive_kek(
    password: &str,
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
    salt: &[u8; 16],
) -> Result<SecretKey, FormatError> {
    validate_kdf_parameters(m_cost_kib, t_cost, p_cost)?;
    let params = KdfParams {
        memory_kib: m_cost_kib,
        iterations: t_cost,
        parallelism: p_cost,
    };
    derive_kek_shared(SecretString::from(password.to_owned()), params, salt).map_err(|error| {
        match error.category() {
            "resource_exhausted" => FormatError::ResourceExhausted,
            "unsupported_kdf_parameters" => FormatError::UnsupportedKdfParameters,
            "invalid_input" => FormatError::InvalidPassword,
            _ => FormatError::CryptographicOperationFailed,
        }
    })
}

fn random_array<const N: usize>() -> Result<[u8; N], FormatError> {
    let mut bytes = [0; N];
    fill(&mut bytes).map_err(|_| FormatError::ResourceExhausted)?;
    Ok(bytes)
}

fn take<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], FormatError> {
    let end = offset
        .checked_add(N)
        .ok_or(FormatError::Malformed("PVMH offset overflow"))?;
    let source = bytes
        .get(offset..end)
        .ok_or(FormatError::Malformed("truncated PVMH"))?;
    let mut output = [0; N];
    output.copy_from_slice(source);
    Ok(output)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, FormatError> {
    Ok(u16::from_le_bytes(take(bytes, offset)?))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, FormatError> {
    Ok(u32::from_le_bytes(take(bytes, offset)?))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, FormatError> {
    Ok(u64::from_le_bytes(take(bytes, offset)?))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
        match result {
            Ok(value) => value,
            Err(error) => panic!("{error}"),
        }
    }

    fn vmk_of(result: Result<SecretKey, FormatError>) -> [u8; 32] {
        **ok(result).expose_secret()
    }

    fn header(password: &str, vmk: &[u8; 32], generation: u64) -> VaultHeader {
        let mut header = ok(VaultHeader::new_with_password(
            vmk, password, generation, [0x22; 16],
        ));
        header.slots[0].m_cost_kib = 19_456;
        header.slots[0].t_cost = 1;
        header.slots[0].p_cost = 1;
        header.slots[0].salt = [0x11; 16];
        header.slots[0].wrap_nonce = [0x33; 24];
        let kek = ok(derive_kek(password, 19_456, 1, 1, &[0x11; 16]));
        let aad = ok(slot_aad(&header.vault_id, 0, &header.slots[0]));
        let wrapped = ok(encrypt_aead(kek.expose_secret(), &[0x33; 24], &aad, vmk));
        header.slots[0].wrapped_vmk.copy_from_slice(&wrapped);
        header.header_mac = ok(compute_mac(
            vmk,
            generation,
            &header.vault_id,
            &header.slots,
        ));
        header
    }

    #[test]
    fn pvmh_v2_encoding_is_exact_and_round_trips() {
        let vmk = [0x5a; 32];
        let header = header("correct horse", &vmk, 7);
        let bytes = ok(header.encode());
        assert_eq!(bytes.len(), PVMH_MIN_LEN);
        assert_eq!(&bytes[..4], b"PVMH");
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 2);
        assert_eq!(bytes[32], 1);
        assert_eq!(bytes[33], 0);
        assert_eq!(ok(VaultHeader::decode(&bytes)), header);
        assert_eq!(
            vmk_of(header.unwrap_vmk_with_password("correct horse")),
            vmk
        );
        assert!(header.unwrap_vmk_with_password("wrong password").is_err());
    }

    #[test]
    fn pvmh_v2_rejects_tampering_and_v1() {
        let vmk = [0xa5; 32];
        let header = header("password", &vmk, 3);
        let encoded = ok(header.encode());

        let mut tampered = encoded.clone();
        tampered[8] ^= 1;
        assert!(
            VaultHeader::decode(&tampered)
                .expect("decode")
                .unwrap_vmk_with_password("password")
                .is_err()
        );

        let mut tampered = encoded.clone();
        tampered[16] ^= 1;
        assert!(
            VaultHeader::decode(&tampered)
                .expect("decode")
                .unwrap_vmk_with_password("password")
                .is_err()
        );

        let mut v1 = encoded;
        v1[4..6].copy_from_slice(&1u16.to_le_bytes());
        assert!(VaultHeader::decode(&v1).is_err());

        let mut reserved = header.encode().expect("encode");
        reserved[33] = 1;
        assert!(VaultHeader::decode(&reserved).is_err());
    }

    #[test]
    fn recovery_slot_can_be_added_without_rewrapping_password() {
        let vmk = [0x33; 32];
        let password_header = header("password", &vmk, 1);
        let code = RecoveryCode::from_entropy([0x77; 20]);
        let with_recovery = ok(password_header.with_recovery_slot(&vmk, &code, 2));
        assert_eq!(with_recovery.slots.len(), 2);
        assert_eq!(with_recovery.slots[0], password_header.slots[0]);
        assert_eq!(
            vmk_of(with_recovery.unwrap_vmk_with_password("password")),
            vmk
        );
        assert_eq!(
            vmk_of(with_recovery.unwrap_vmk_with_recovery(&code.display())),
            vmk
        );

        let without = ok(with_recovery.without_recovery_slot(&vmk, 3));
        assert_eq!(without.slots.len(), 1);
        assert_eq!(without.slots[0], password_header.slots[0]);
        assert_eq!(vmk_of(without.unwrap_vmk_with_password("password")), vmk);
    }

    #[test]
    fn password_rewrap_keeps_recovery_slot_valid() {
        let vmk = [0x44; 32];
        let code = RecoveryCode::from_entropy([0x55; 20]);
        let initial = ok(header("old", &vmk, 1).with_recovery_slot(&vmk, &code, 2));
        let changed = ok(initial.rewrap_password(&vmk, "new", 3));
        assert_ne!(changed.slots[0].salt, initial.slots[0].salt);
        assert_eq!(changed.slots[1], initial.slots[1]);
        assert!(changed.unwrap_vmk_with_password("old").is_err());
        assert_eq!(vmk_of(changed.unwrap_vmk_with_password("new")), vmk);
        assert_eq!(
            vmk_of(changed.unwrap_vmk_with_recovery(&code.canonical())),
            vmk
        );
    }

    #[test]
    fn pvmh_v2_rejects_invalid_kdf_and_slot_layouts() {
        let vmk = [0x66; 32];
        let header = header("password", &vmk, 1);
        for (m, t, p) in [
            (19_455, 1, 1),
            (262_145, 1, 1),
            (19_456, 0, 1),
            (19_456, 7, 1),
            (19_456, 1, 0),
            (19_456, 1, 9),
            (63, 1, 8),
        ] {
            let mut invalid = header.clone();
            invalid.slots[0].m_cost_kib = m;
            invalid.slots[0].t_cost = t;
            invalid.slots[0].p_cost = p;
            assert!(invalid.encode().is_err());
        }
    }

    #[test]
    fn password_is_nfc_normalized() {
        let vmk = [0x88; 32];
        let header = header("cafe\u{301}", &vmk, 1);
        assert_eq!(vmk_of(header.unwrap_vmk_with_password("café")), vmk);
    }

    #[test]
    fn pvmh_v2_new_uses_fresh_randomness() {
        let first = ok(VaultHeader::new_with_password(
            &[1; 32], "password", 1, [2; 16],
        ));
        let second = ok(VaultHeader::new_with_password(
            &[1; 32], "password", 1, [2; 16],
        ));
        assert_eq!(first.slots[0].m_cost_kib, 262_144);
        assert_eq!(first.slots[0].t_cost, 3);
        assert_eq!(first.slots[0].p_cost, 1);
        assert_ne!(first.slots[0].salt, second.slots[0].salt);
        assert_ne!(first.slots[0].wrap_nonce, second.slots[0].wrap_nonce);
    }
}
