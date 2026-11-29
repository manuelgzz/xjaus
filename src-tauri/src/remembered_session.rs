//! Persist only the Microsoft refresh token, never the complete Xbox bundle.
//! The encrypted record is separate from historical credentials and is never
//! returned to the renderer. Explicit logout replaces it with an empty record.
use crate::auth::TokenBundle;
use std::sync::atomic::{AtomicBool, Ordering};
static SAVED: AtomicBool = AtomicBool::new(false);
pub fn storage() -> &'static str {
    if SAVED.load(Ordering::SeqCst) { "secure" } else { "memory (session only)" }
}

#[cfg(test)]
pub fn save(_: &TokenBundle) -> Result<(), String> { Ok(()) }
#[cfg(test)]
pub fn load() -> Result<Option<TokenBundle>, String> { Ok(None) }
#[cfg(test)]
pub fn clear() -> Result<(), String> { Ok(()) }

#[cfg(not(test))]
mod implementation {
    use super::*;
    use std::{fs, path::{Path, PathBuf}};
    use zeroize::Zeroizing;
    const LIMIT: usize = 65536;

    fn root() -> Result<PathBuf, String> {
        #[cfg(target_os = "android")]
        let root = crate::android_paths::root()?.join("remembered");
        #[cfg(windows)]
        let root = crate::windows_fs::root("remembered")?;
        #[cfg(all(unix, not(target_os = "android")))]
        let root = crate::settings::root()?.join("remembered");
        #[cfg(windows)]
        crate::windows_fs::directory(&root)?;
        #[cfg(unix)] {
            use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
            unsafe extern "C" { fn geteuid() -> u32; }
            match fs::DirBuilder::new().recursive(true).mode(0o700).create(&root) {
                Ok(()) => (), Err(_) => return Err("Cannot create session storage".into()),
            }
            let m = fs::symlink_metadata(&root).map_err(|_| "Cannot inspect session storage")?;
            if !m.is_dir() || m.uid() != unsafe { geteuid() } { return Err("Unsafe session storage".into()); }
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).map_err(|_| "Cannot protect session storage")?;
        }
        Ok(root)
    }
    fn write(path: &Path, data: &[u8]) -> Result<(), String> {
        #[cfg(windows)]
        return crate::windows_fs::write(path, data);
        #[cfg(unix)] {
            use std::{io::Write, os::unix::fs::OpenOptionsExt};
            let mut nonce = [0u8; 16];
            getrandom::getrandom(&mut nonce).map_err(|_| "Session storage nonce unavailable")?;
            let tmp = path.with_extension(format!("{}.tmp", hex::encode(nonce)));
            let result = (|| {
                let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(|_| "Cannot create session record")?;
                f.write_all(data).map_err(|_| "Cannot write session record")?;
                f.sync_all().map_err(|_| "Cannot sync session record")?;
                fs::rename(&tmp, path).map_err(|_| "Cannot commit session record")?;
                fs::File::open(path.parent().ok_or("Missing parent")?).and_then(|d| d.sync_all()).map_err(|_| "Cannot sync session directory")?;
                Ok(())
            })();
            let _ = fs::remove_file(tmp);
            result
        }
    }
    fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("Cannot inspect session record".into()),
            Ok(m) if !m.is_file() || m.len() > LIMIT as u64 => return Err("Unsafe session record".into()),
            _ => (),
        }
        #[cfg(windows)]
        let bytes = crate::windows_fs::read(path, LIMIT as u64)?;
        #[cfg(unix)]
        let bytes = {
            use std::{io::Read, os::unix::fs::{OpenOptionsExt, MetadataExt, PermissionsExt}};
            unsafe extern "C" { fn geteuid() -> u32; }
            let f = fs::OpenOptions::new().read(true).custom_flags(0x20000).open(path).map_err(|_| "Cannot read session record")?;
            let m = f.metadata().map_err(|_| "Cannot inspect session record")?;
            if !m.is_file() || m.uid() != unsafe { geteuid() } || m.permissions().mode() & 0o077 != 0 || m.nlink() != 1 { return Err("Unsafe session record".into()); }
            let mut b = Vec::new();
            f.take((LIMIT+1) as u64).read_to_end(&mut b).map_err(|_| "Cannot read session record")?;
            b
        };
        if bytes.len() > LIMIT { return Err("Session record too large".into()); }
        Ok((!bytes.is_empty()).then_some(bytes))
    }
    pub fn save(bundle: &TokenBundle) -> Result<(), String> {
        let path = root()?.join("refresh.enc");
        let token = bundle.refresh_token.expose().as_bytes();
        // Replace any previous account before writing new credentials. An error
        // must not cause an older account to be silently restored next launch.
        let result = (|| {
            write(&path, &[])?;
            if token.is_empty() || token.len() > LIMIT - 128 { return Err("Invalid refresh token".into()); }
            let encrypted = platform::encrypt(token)?;
            write(&path, &encrypted)
        })();
        SAVED.store(result.is_ok(), Ordering::SeqCst);
        if result.is_err() { eprintln!("XJAUS: secure session storage unavailable; memory only"); }
        result
    }
    pub fn load() -> Result<Option<TokenBundle>, String> {
        let Some(bytes) = read(&root()?.join("refresh.enc"))? else { return Ok(None); };
        let plain = platform::decrypt(&bytes)?;
        let text = std::str::from_utf8(&plain).map_err(|_| "Invalid stored refresh token")?;
        if text.is_empty() { return Err("Invalid stored refresh token".into()); }
        // Minimal bundle consumed by refresh_bundle, which re-derives all Xbox tokens.
        let seed: TokenBundle = serde_json::from_value(serde_json::json!({"refresh_token":text,"acquired_at_unix":0})).map_err(|_| "Invalid stored session")?;
        SAVED.store(true, Ordering::SeqCst);
        Ok(Some(seed))
    }
    pub fn clear() -> Result<(), String> {
        SAVED.store(false, Ordering::SeqCst);
        // Even if the key store is unavailable, an empty durable record prevents
        // restoration. If the write fails, destroy the key as a second defence.
        match root().and_then(|p| write(&p.join("refresh.enc"), &[])) {
            Ok(()) => Ok(()),
            Err(error) => platform::delete_key().map_err(|_| error),
        }
    }

    #[cfg(not(target_os = "android"))]
    mod platform {
        use super::*;
        use chacha20poly1305::{XChaCha20Poly1305, XNonce, aead::{Aead, KeyInit}};
        fn entry() -> Result<keyring::Entry, String> {
            keyring::Entry::new("io.github.xjaus.xjaus", "remembered-refresh-key-v1").map_err(|_| "System credential store unavailable".into())
        }
        fn key(create: bool) -> Result<Zeroizing<Vec<u8>>, String> {
            let entry = entry()?;
            match entry.get_secret() {
                Ok(v) if v.len() == 32 => Ok(Zeroizing::new(v)),
                Err(keyring::Error::NoEntry) if create => {
                    let mut key = Zeroizing::new(vec![0u8;32]);
                    getrandom::getrandom(&mut key).map_err(|_| "Cannot generate session key")?;
                    entry.set_secret(&key).map_err(|_| "Cannot save session key")?;
                    Ok(key)
                }
                _ => Err("Session key unavailable".into()),
            }
        }
        pub fn encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
            let key = key(true)?;
            let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| "Invalid session key")?;
            let mut nonce = [0u8;24];
            getrandom::getrandom(&mut nonce).map_err(|_| "Cannot generate session nonce")?;
            let mut out = nonce.to_vec();
            out.extend(cipher.encrypt(XNonce::from_slice(&nonce), plain).map_err(|_| "Cannot encrypt session")?);
            Ok(out)
        }
        pub fn decrypt(data: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
            if data.len() < 40 { return Err("Invalid encrypted session".into()); }
            let key = key(false)?;
            let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| "Invalid session key")?;
            cipher.decrypt(XNonce::from_slice(&data[..24]), &data[24..]).map(Zeroizing::new).map_err(|_| "Cannot decrypt session".into())
        }
        pub fn delete_key() -> Result<(), String> {
            match entry()?.delete_credential() { Ok(()) | Err(keyring::Error::NoEntry) => Ok(()), _ => Err("Cannot remove session key".into()) }
        }
    }

    #[cfg(target_os = "android")]
    mod platform {
        use super::*;
        use jni::{JNIEnv, JavaVM, objects::{JObject, JValue, JByteArray}, errors::Result as JResult};
        const ALIAS: &str = "io.github.xjaus.xjaus.refresh.v1";
        fn run<T>(f: impl FnOnce(&mut JNIEnv<'_>) -> JResult<T>) -> Result<T, String> {
            let vm = unsafe { JavaVM::from_raw(ndk_context::android_context().vm().cast()) }.map_err(|_| "Android Keystore JVM unavailable")?;
            let mut env = vm.attach_current_thread().map_err(|_| "Android Keystore thread unavailable")?;
            let result = f(&mut env);
            if env.exception_check().unwrap_or(false) { let _ = env.exception_clear(); }
            result.map_err(|_| "Android Keystore operation failed".into())
        }
        fn store<'a>(env: &mut JNIEnv<'a>) -> JResult<JObject<'a>> {
            let provider = env.new_string("AndroidKeyStore")?;
            let store = env.call_static_method("java/security/KeyStore","getInstance","(Ljava/lang/String;)Ljava/security/KeyStore;",&[JValue::Object(&provider)])?.l()?;
            env.call_method(&store,"load","(Ljava/security/KeyStore$LoadStoreParameter;)V",&[JValue::Object(&JObject::null())])?;
            Ok(store)
        }
        fn key<'a>(env: &mut JNIEnv<'a>, create: bool) -> JResult<JObject<'a>> {
            let store = store(env)?;
            let alias = env.new_string(ALIAS)?;
            if env.call_method(&store,"containsAlias","(Ljava/lang/String;)Z",&[JValue::Object(&alias)])?.z()? {
                return env.call_method(&store,"getKey","(Ljava/lang/String;[C)Ljava/security/Key;",&[JValue::Object(&alias),JValue::Object(&JObject::null())])?.l();
            }
            if !create { return Err(jni::errors::Error::NullPtr("missing Android Keystore key")); }
            let aes = env.new_string("AES")?;
            let provider = env.new_string("AndroidKeyStore")?;
            let generator = env.call_static_method("javax/crypto/KeyGenerator","getInstance","(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;",&[JValue::Object(&aes),JValue::Object(&provider)])?.l()?;
            let builder = env.new_object("android/security/keystore/KeyGenParameterSpec$Builder","(Ljava/lang/String;I)V",&[JValue::Object(&alias),JValue::Int(3)])?;
            for (method, text) in [("setBlockModes","GCM"),("setEncryptionPaddings","NoPadding")] {
                let value = env.new_string(text)?;
                let array = env.new_object_array(1,"java/lang/String",&value)?;
                env.call_method(&builder,method,"([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",&[JValue::Object(&array)])?;
            }
            env.call_method(&builder,"setKeySize","(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;",&[JValue::Int(256)])?;
            let spec = env.call_method(&builder,"build","()Landroid/security/keystore/KeyGenParameterSpec;",&[])?.l()?;
            env.call_method(&generator,"init","(Ljava/security/spec/AlgorithmParameterSpec;)V",&[JValue::Object(&spec)])?;
            env.call_method(&generator,"generateKey","()Ljavax/crypto/SecretKey;",&[])?.l()
        }
        fn cipher<'a>(env: &mut JNIEnv<'a>) -> JResult<JObject<'a>> {
            let name = env.new_string("AES/GCM/NoPadding")?;
            env.call_static_method("javax/crypto/Cipher","getInstance","(Ljava/lang/String;)Ljavax/crypto/Cipher;",&[JValue::Object(&name)])?.l()
        }
        pub fn encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
            run(|env| {
                let key = key(env,true)?;
                let cipher = cipher(env)?;
                env.call_method(&cipher,"init","(ILjava/security/Key;)V",&[JValue::Int(1),JValue::Object(&key)])?;
                let input = env.byte_array_from_slice(plain)?;
                let output = env.call_method(&cipher,"doFinal","([B)[B",&[JValue::Object(&input)])?.l()?;
                let iv = env.call_method(&cipher,"getIV","()[B",&[])?.l()?;
                let mut out = env.convert_byte_array(JByteArray::from(iv))?;
                if out.len()!=12 { return Err(jni::errors::Error::NullPtr("invalid GCM IV")); }
                out.extend(env.convert_byte_array(JByteArray::from(output))?);
                Ok(out)
            })
        }
        pub fn decrypt(data: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
            if data.len()<28 { return Err("Invalid encrypted Android session".into()); }
            run(|env| {
                let key = key(env,false)?;
                let cipher = cipher(env)?;
                let iv = env.byte_array_from_slice(&data[..12])?;
                let spec = env.new_object("javax/crypto/spec/GCMParameterSpec","(I[B)V",&[JValue::Int(128),JValue::Object(&iv)])?;
                env.call_method(&cipher,"init","(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V",&[JValue::Int(2),JValue::Object(&key),JValue::Object(&spec)])?;
                let input = env.byte_array_from_slice(&data[12..])?;
                let output = env.call_method(&cipher,"doFinal","([B)[B",&[JValue::Object(&input)])?.l()?;
                Ok(Zeroizing::new(env.convert_byte_array(JByteArray::from(output))?))
            })
        }
        pub fn delete_key() -> Result<(), String> {
            run(|env| {
                let store = store(env)?;
                let alias = env.new_string(ALIAS)?;
                env.call_method(&store,"deleteEntry","(Ljava/lang/String;)V",&[JValue::Object(&alias)])?;
                Ok(())
            })
        }
    }
}
#[cfg(not(test))]
pub use implementation::{save,load,clear};
