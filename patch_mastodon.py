import re

with open("bytescape/src-tauri/src/connectors/mastodon.rs", "r") as f:
    text = f.read()

text = re.sub(
    r"(external_thumb: None,)(\n\s*reposted_by: None,)",
    r"\1\n        community_id: None,\n        community_name: None,\n        title: None,\n        upvote_count: None,\n        downvote_count: None,\2",
    text,
    flags=re.DOTALL
)

with open("bytescape/src-tauri/src/connectors/mastodon.rs", "w") as f:
    f.write(text)
