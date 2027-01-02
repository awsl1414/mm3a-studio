//! `/api/v2/account/mine` 社区账号资料 DTO（宽容兼容多别名与嵌套字段）。

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

use super::response::{FlexId, first_non_empty};

/// `/api/v2/account/mine` 返回的当前登录用户资料（宽容兼容多别名字段）。
#[derive(Default, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityAccountProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_pic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
}

#[derive(Deserialize)]
struct RawCommunityAccountProfile {
    #[serde(default, rename = "userUuid")]
    user_uuid_camel: Option<String>,
    #[serde(default)]
    useruuid: Option<String>,
    #[serde(default)]
    user_uuid: Option<String>,
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    id: Option<FlexId>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default, rename = "userName")]
    user_name_camel: Option<String>,
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default, rename = "nickName")]
    nick_name_camel: Option<String>,
    #[serde(default)]
    nick_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    mail: Option<String>,
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    mobile: Option<String>,
    #[serde(default, rename = "phoneNumber")]
    phone_number: Option<String>,
    #[serde(default)]
    profilepic: Option<String>,
    #[serde(default, rename = "profilePic")]
    profile_pic_camel: Option<String>,
    #[serde(default)]
    profile_pic: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
    #[serde(default, rename = "avatarUrl")]
    avatar_url: Option<String>,
    #[serde(default, rename = "headImg")]
    head_img: Option<String>,
    #[serde(default)]
    headimg: Option<String>,
    #[serde(default)]
    bio: Option<String>,
    #[serde(default)]
    desc: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    signature: Option<String>,
    #[serde(default)]
    user: Option<Box<Self>>,
}

impl RawCommunityAccountProfile {
    fn into_profile(self) -> CommunityAccountProfile {
        let nested = self.user.map(|u| u.into_profile());
        let nested_ref = nested.as_ref();
        CommunityAccountProfile {
            user_uuid: first_non_empty([
                self.user_uuid_camel,
                self.useruuid,
                self.user_uuid,
                self.uuid,
                self.id.map(|v| v.0),
                nested_ref.and_then(|n| n.user_uuid.clone()),
            ]),
            username: first_non_empty([
                self.username,
                self.user_name_camel,
                self.user_name,
                nested_ref.and_then(|n| n.username.clone()),
            ]),
            nickname: first_non_empty([
                self.nickname,
                self.nick_name_camel,
                self.nick_name,
                nested_ref.and_then(|n| n.nickname.clone()),
            ]),
            email: first_non_empty([
                self.email,
                self.mail,
                nested_ref.and_then(|n| n.email.clone()),
            ]),
            phone: first_non_empty([
                self.phone,
                self.mobile,
                self.phone_number,
                nested_ref.and_then(|n| n.phone.clone()),
            ]),
            profile_pic: first_non_empty([
                self.profilepic,
                self.profile_pic_camel,
                self.profile_pic,
                self.avatar,
                self.avatar_url,
                self.head_img,
                self.headimg,
                nested_ref.and_then(|n| n.profile_pic.clone()),
            ]),
            bio: first_non_empty([
                self.bio,
                self.desc,
                self.description,
                self.signature,
                nested_ref.and_then(|n| n.bio.clone()),
            ]),
        }
    }
}

impl fmt::Debug for CommunityAccountProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let masked_email = self
            .email
            .as_deref()
            .map(crate::credentials::mask_account_hint);
        let masked_phone = self
            .phone
            .as_deref()
            .map(crate::credentials::mask_account_hint);
        f.debug_struct("CommunityAccountProfile")
            .field("user_uuid", &self.user_uuid)
            .field("username", &self.username)
            .field("nickname", &self.nickname)
            .field("email", &masked_email)
            .field("phone", &masked_phone)
            .field("profile_pic", &self.profile_pic)
            .field("bio", &self.bio)
            .finish()
    }
}

impl<'de> Deserialize<'de> for CommunityAccountProfile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawCommunityAccountProfile::deserialize(deserializer)?;
        Ok(raw.into_profile())
    }
}
