//! 社区评论、标签分类与适用设备型号列表接口。

use reqwest::Method;
use serde_json::Value;

use crate::error::CommunityError;
use crate::models::{CommunityComment, CommunityCommentCreateRequest, CommunityTagItem};

use super::CommunityClient;
use super::http::{
    append_query_params, decode_envelope_or_direct_list, extract_envelope_payload_allow_null,
};

impl CommunityClient {
    /// 获取调音评论列表（`GET /api/v2/peq-config-comments/all?peqConfigUuid=...`）。
    ///
    /// 已登录时自动附带可选鉴权头（与官方 Web 客户端一致），未登录时匿名请求。
    pub async fn list_peq_comments(&self, peq_config_uuid: &str) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-comments/all";
        let base_url = self.community_url("v2", "peq-config-comments/all");
        let url = append_query_params(&base_url, &[("peqConfigUuid", peq_config_uuid.to_owned())]);
        let builder = self.optional_auth_request(Method::GET, url).await;
        self.send_for_value(builder, label).await
    }

    /// 获取强类型调音评论列表（`GET /api/v2/peq-config-comments/all?peqConfigUuid=...`）。
    ///
    /// 兼容直接数组、`{ code, data: [...] }` 及 `{ code, data: { list | rows | records: [...] } }` 分页信封；
    /// 已登录时自动附带可选鉴权头，未登录时匿名请求。
    pub async fn list_peq_comments_typed(
        &self,
        peq_config_uuid: &str,
    ) -> Result<Vec<CommunityComment>, CommunityError> {
        let trimmed_id = peq_config_uuid.trim();
        if trimmed_id.is_empty() {
            return Err(CommunityError::InvalidPathSegment {
                param: "peqConfigUuid",
                reason: "不能为空".to_owned(),
            });
        }
        let label = "GET api/v2/peq-config-comments/all";
        let base_url = self.community_url("v2", "peq-config-comments/all");
        let url = append_query_params(&base_url, &[("peqConfigUuid", trimmed_id.to_owned())]);
        let builder = self.optional_auth_request(Method::GET, url).await;
        let resp = self.send_json_request(builder, label).await?;
        let mut comments: Vec<CommunityComment> =
            decode_envelope_or_direct_list(resp, label).await?;
        for comment in &mut comments {
            if comment.config_id.is_empty() {
                trimmed_id.clone_into(&mut comment.config_id);
            }
        }
        Ok(comments)
    }

    /// 发表调音评论（`POST /api/v2/peq-config-comments`）。
    pub async fn create_peq_comment(
        &self,
        req: &CommunityCommentCreateRequest,
    ) -> Result<Value, CommunityError> {
        let label = "POST api/v2/peq-config-comments";
        let url = self.community_url("v2", "peq-config-comments");
        let builder = self.auth_request(Method::POST, url).await?.json(req);
        self.send_for_value(builder, label).await
    }

    /// 发表调音评论并校验业务状态码信封（`POST /api/v2/peq-config-comments`）。
    ///
    /// 若服务端返回完整或部分评论对象则解析为 `Some(CommunityComment)`；若仅返回空确认 `{ code: 0, data: {} }` 则返回 `Ok(None)`。
    pub async fn create_peq_comment_typed(
        &self,
        req: &CommunityCommentCreateRequest,
    ) -> Result<Option<CommunityComment>, CommunityError> {
        let label = "POST api/v2/peq-config-comments";
        let url = self.community_url("v2", "peq-config-comments");
        let builder = self.auth_request(Method::POST, url).await?.json(req);
        let val = self.send_for_value(builder, label).await?;
        let payload = extract_envelope_payload_allow_null(val, label)?;
        if payload.is_null() {
            return Ok(None);
        }
        if let Some(obj) = payload.as_object()
            && obj.is_empty()
        {
            return Ok(None);
        }
        let comment: CommunityComment =
            serde_json::from_value(payload).map_err(|err| CommunityError::Decode {
                endpoint: label.to_owned(),
                message: err.to_string(),
            })?;
        if comment.id.is_empty() && comment.content.is_empty() && comment.author_name.is_empty() {
            return Ok(None);
        }
        Ok(Some(comment))
    }

    /// 获取 PEQ 标签列表（`GET /api/v2/peq-config-tags/list`）。
    pub async fn list_peq_tags(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-tags/list";
        self.send_for_value(self.api_http.get(self.community_tags_url()), label)
            .await
    }

    /// 获取强类型社区 PEQ 标签列表（`GET /api/v2/peq-config-tags/list`）。
    pub async fn list_peq_tag_items(&self) -> Result<Vec<CommunityTagItem>, CommunityError> {
        let label = "GET api/v2/peq-config-tags/list";
        let resp = self
            .send_json_request(self.api_http.get(self.community_tags_url()), label)
            .await?;
        decode_envelope_or_direct_list(resp, label).await
    }

    /// 获取 PEQ 标签分类列表（`GET /api/v2/peq-config-tags/typelist`）。
    pub async fn list_peq_tag_types(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/peq-config-tags/typelist";
        let url = self.community_url("v2", "peq-config-tags/typelist");
        self.send_for_value(self.api_http.get(url), label).await
    }

    /// 获取适用设备型号列表（`GET /api/v2/headphone-models/list`）。
    pub async fn list_device_models(&self) -> Result<Value, CommunityError> {
        let label = "GET api/v2/headphone-models/list";
        let url = self.community_url("v2", "headphone-models/list");
        self.send_for_value(self.api_http.get(url), label).await
    }
}

#[cfg(test)]
mod comment_envelope_tests {
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::super::http::{current_unix_sec, decode_list_value};
    use super::*;
    use crate::auth::AccountSessionTokens;

    async fn spawn_single_response_server(status: u16, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("测试监听端口绑定失败");
        let addr = listener.local_addr().expect("读取本地地址失败");
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn decode_list_value_handles_all_comment_envelopes_and_errors() {
        let direct: Vec<CommunityComment> = decode_list_value(
            serde_json::json!([
                {
                    "id": "c-1",
                    "authorName": "ListenerA",
                    "content": "直出数组测试",
                    "createdAtMs": 1_735_540_000_000_i64
                }
            ]),
            "test",
        )
        .expect("直接数组应解码成功");
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].id, "c-1");

        let data_arr: Vec<CommunityComment> = decode_list_value(
            serde_json::json!({
                "code": 0,
                "data": [{ "uuid": "c-2", "nickname": "ListenerB", "content": "信封数组" }]
            }),
            "test",
        )
        .expect("信封数组应解码成功");
        assert_eq!(data_arr.len(), 1);
        assert_eq!(data_arr[0].author_name, "ListenerB");

        for key in ["list", "rows", "records"] {
            let paged: Vec<CommunityComment> = decode_list_value(
                serde_json::json!({
                    "code": 200,
                    "data": {
                        key: [{ "id": "c-page", "author": "PagedUser", "content": key }]
                    }
                }),
                "test",
            )
            .expect("分页信封应解码成功");
            assert_eq!(paged.len(), 1);
            assert_eq!(paged[0].content, key);
        }

        let empty: Vec<CommunityComment> =
            decode_list_value(serde_json::json!({ "code": 0, "data": null }), "test")
                .expect("成功码空数据应返回空列表");
        assert_eq!(empty.len(), 0);

        let api_err = decode_list_value::<CommunityComment>(
            serde_json::json!({ "code": 4003, "message": "无权访问评论", "data": null }),
            "test",
        )
        .expect_err("业务错误码不得被吞掉");
        assert!(matches!(
            api_err,
            CommunityError::ApiError { code: 4003, .. }
        ));
    }

    #[tokio::test]
    async fn list_peq_comments_typed_fills_missing_config_id_and_rejects_empty_id() {
        let base = spawn_single_response_server(
            200,
            r#"{"code":0,"data":{"records":[{"id":"cmt-1","user":{"nickname":"DeskHiFi","profilepic":"profilepic/u1.png"},"content":"中频很自然","createdAt":"2026-03-01T10:00:00Z"}]}}"#,
        )
        .await;
        let client = CommunityClient::with_base_urls(&base, &base).expect("构建客户端失败");

        let empty_err = client
            .list_peq_comments_typed("   ")
            .await
            .expect_err("空 peqConfigUuid 必须拒绝");
        assert!(matches!(
            empty_err,
            CommunityError::InvalidPathSegment {
                param: "peqConfigUuid",
                ..
            }
        ));

        let comments = client
            .list_peq_comments_typed("preset-42")
            .await
            .expect("强类型评论拉取应成功");
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].id, "cmt-1");
        assert_eq!(comments[0].config_id, "preset-42");
        assert_eq!(comments[0].author_name, "DeskHiFi");
        assert_eq!(comments[0].avatar_url.as_deref(), Some("profilepic/u1.png"));
        assert_eq!(comments[0].content, "中频很自然");
        assert_eq!(comments[0].created_at_ms, 1_772_359_200_000);
    }

    #[tokio::test]
    async fn list_peq_comments_typed_attaches_optional_auth_when_signed_in() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(tokio::sync::Mutex::new(String::new()));
        let captured_srv = Arc::clone(&captured);

        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = vec![0_u8; 4096];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                *captured_srv.lock().await = String::from_utf8_lossy(&buf[..n]).into_owned();
                let body = r#"{"code":0,"desc":"success","data":[]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let base = format!("http://{addr}");
        let creds = Arc::new(crate::InMemoryCredentialStore::new());
        let client = CommunityClient::with_base_urls(&base, &base)
            .expect("构建客户端失败")
            .with_credential_store(creds);
        let now = current_unix_sec();
        client
            .set_session(AccountSessionTokens {
                access_token: "test-tok-123".to_owned(),
                refresh_token: String::new(),
                expires_at_unix_sec: now + 3600,
            })
            .await;

        let comments = client
            .list_peq_comments_typed("preset-auth-test")
            .await
            .expect("空数组响应应正常解码");
        assert_eq!(comments.len(), 0);

        let raw_req = captured.lock().await.to_ascii_lowercase();
        assert!(
            raw_req.contains("authorization: bearer test-tok-123"),
            "已登录时应附带 Authorization 头，实际请求：{raw_req}"
        );
        assert!(
            raw_req.contains("token: test-tok-123"),
            "已登录时应附带 token 头，实际请求：{raw_req}"
        );
    }
}
