use jsonwebtoken::{
    Algorithm, EncodingKey,
    jwk::{Jwk, JwkSet, PublicKeyUse},
};
use rsa::{PrivateKey, pkcs1::EncodeRsaPrivateKey};

pub(super) const KID: &str = "test-key-1";

pub(super) struct OidcSigningFixture {
    pub(super) key: EncodingKey,
    pub(super) jwks_json: String,
}

impl OidcSigningFixture {
    // Generate test-only material in memory and publish only its public key.
    pub(super) fn generate() -> Self {
        let private_key = PrivateKey::new(&mut rand::rngs::SysRng, 2048)
            .expect("generate the test RSA signing key");
        let der = private_key
            .to_pkcs1_der()
            .expect("encode the test RSA signing key");
        let key = EncodingKey::from_rsa_der(der.as_bytes());
        let mut jwk =
            Jwk::from_encoding_key(&key, Algorithm::RS256).expect("derive the test public JWK");
        jwk.common.key_id = Some(KID.into());
        jwk.common.public_key_use = Some(PublicKeyUse::Signature);
        let jwks_json =
            serde_json::to_string(&JwkSet { keys: vec![jwk] }).expect("encode the test JWKS");
        Self { key, jwks_json }
    }
}
