#![allow(dead_code)]

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EmailProvider {
    Resend,
    Brevo,
}

#[derive(Debug, Clone)]
pub(crate) struct EmailConfig {
    pub provider: EmailProvider,
    pub api_key: String,
    pub from: String,
}

impl EmailConfig {
    pub(crate) fn from_env() -> Option<Self> {
        let provider_raw = std::env::var("FLOWRUN_EMAIL_PROVIDER").ok()?;
        let provider = match provider_raw.trim().to_ascii_lowercase().as_str() {
            "resend" => EmailProvider::Resend,
            "brevo" => EmailProvider::Brevo,
            _ => return None,
        };
        let api_key = std::env::var("FLOWRUN_EMAIL_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let from = std::env::var("FLOWRUN_EMAIL_FROM")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        Some(Self {
            provider,
            api_key,
            from,
        })
    }
}

pub(crate) trait EmailSender: Send + Sync {
    fn send_reset_otp(
        &self,
        to_email: &str,
        recipient_name: &str,
        code: &str,
    ) -> Result<(), String>;
}

pub(crate) struct CurlEmailSender {
    cfg: EmailConfig,
}

fn escape_curl_config_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' => {}
            c => out.push(c),
        }
    }
    out
}

fn parse_from_address(from: &str) -> (String, String) {
    let trimmed = from.trim();
    if let (Some(lt), Some(gt)) = (trimmed.rfind('<'), trimmed.rfind('>')) {
        if gt > lt {
            let name = trimmed[..lt].trim().trim_matches('"').to_string();
            let email = trimmed[lt + 1..gt].trim().to_string();
            if !email.is_empty() {
                return (
                    if name.is_empty() {
                        "FlowRizn".to_string()
                    } else {
                        name
                    },
                    email,
                );
            }
        }
    }
    ("FlowRizn".to_string(), trimmed.to_string())
}

impl CurlEmailSender {
    pub(crate) fn new(cfg: EmailConfig) -> Self {
        Self { cfg }
    }

    pub(crate) fn build_curl_config_and_payload(
        cfg: &EmailConfig,
        to_email: &str,
        recipient_name: &str,
        code: &str,
    ) -> (String, String) {
        let safe_name = if recipient_name.trim().is_empty() {
            "Mahasiswa"
        } else {
            recipient_name.trim()
        };
        let subject = "Kode Reset Password FlowRizn";
        let text_body = format!(
            "Halo {safe_name},\n\n\
             Berikut kode verifikasi 6 digit untuk mereset password akun FlowRizn Anda:\n\n\
             {code}\n\n\
             Kode ini berlaku selama 15 menit dan hanya dapat digunakan satu kali.\n\
             Jika Anda tidak meminta reset password, abaikan email ini.\n\n\
             Salam,\nFlowRizn"
        );
        let (url, auth_header, payload_json) = match cfg.provider {
            EmailProvider::Resend => {
                let payload = serde_json::json!({
                    "from": cfg.from,
                    "to": [to_email],
                    "subject": subject,
                    "text": text_body,
                })
                .to_string();
                (
                    "https://api.resend.com/emails",
                    format!("Authorization: Bearer {}", cfg.api_key),
                    payload,
                )
            }
            EmailProvider::Brevo => {
                let (sender_name, sender_email) = parse_from_address(&cfg.from);
                let payload = serde_json::json!({
                    "sender": {
                        "name": sender_name,
                        "email": sender_email,
                    },
                    "to": [{
                        "email": to_email,
                        "name": safe_name,
                    }],
                    "subject": subject,
                    "textContent": text_body,
                })
                .to_string();
                (
                    "https://api.brevo.com/v3/smtp/email",
                    format!("api-key: {}", cfg.api_key),
                    payload,
                )
            }
        };

        let curl_cfg = format!(
            "url = \"{}\"\n\
             request = \"POST\"\n\
             header = \"Content-Type: application/json\"\n\
             header = \"{}\"\n\
             data-raw = \"{}\"\n",
            escape_curl_config_value(url),
            escape_curl_config_value(&auth_header),
            escape_curl_config_value(&payload_json),
        );
        (curl_cfg, payload_json)
    }
}

impl EmailSender for CurlEmailSender {
    fn send_reset_otp(
        &self,
        to_email: &str,
        recipient_name: &str,
        code: &str,
    ) -> Result<(), String> {
        let (curl_cfg, _payload) =
            Self::build_curl_config_and_payload(&self.cfg, to_email, recipient_name, code);
        let mut child = Command::new("/usr/bin/curl")
            .args([
                "-sS",
                "--fail-with-body",
                "--max-time",
                "10",
                "--config",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("gagal menjalankan curl: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(curl_cfg.as_bytes())
                .map_err(|e| format!("gagal mengirim konfigurasi email: {e}"))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("gagal menunggu curl: {e}"))?;
        if !out.status.success() {
            return Err("gagal mengirim email kode reset".into());
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct MockEmailSender {
    pub sent: Mutex<Vec<(String, String, String)>>,
    pub fail_next: Mutex<Option<String>>,
}

impl EmailSender for MockEmailSender {
    fn send_reset_otp(
        &self,
        to_email: &str,
        recipient_name: &str,
        code: &str,
    ) -> Result<(), String> {
        if let Ok(mut f) = self.fail_next.lock() {
            if let Some(err) = f.take() {
                return Err(err);
            }
        }
        if let Ok(mut s) = self.sent.lock() {
            s.push((
                to_email.to_string(),
                recipient_name.to_string(),
                code.to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_email_builder_puts_api_key_in_stdin_config_not_cli_args() {
        let resend = EmailConfig {
            provider: EmailProvider::Resend,
            api_key: "re_secret_123\"\\x".into(),
            from: "FlowRizn <no-reply@sltwn.sbs>".into(),
        };
        let (rcfg, rpay) = CurlEmailSender::build_curl_config_and_payload(
            &resend,
            "budi@kampus.ac.id",
            "Budi Santoso",
            "482910",
        );
        assert!(rcfg.contains("https://api.resend.com/emails"));
        assert!(rcfg.contains("Authorization: Bearer re_secret_123\\\"\\\\x"));
        assert!(rcfg.contains("data-raw ="));
        assert!(rpay.contains("482910"));
        assert!(rpay.contains("15 menit"));
        assert!(!rpay.contains('—'));

        let brevo = EmailConfig {
            provider: EmailProvider::Brevo,
            api_key: "xkeysib_secret_999".into(),
            from: "FlowRizn <no-reply@sltwn.sbs>".into(),
        };
        let (bcfg, bpay) = CurlEmailSender::build_curl_config_and_payload(
            &brevo,
            "ani@kampus.ac.id",
            "Ani",
            "123456",
        );
        assert!(bcfg.contains("https://api.brevo.com/v3/smtp/email"));
        assert!(bcfg.contains("api-key: xkeysib_secret_999"));
        assert!(bpay.contains("123456"));
        assert!(bpay.contains("15 menit"));
        assert!(!bpay.contains('—'));
        assert!(bpay.contains("no-reply@sltwn.sbs"));
    }
}
