import re

with open("bytescape/src-tauri/src/connectors/bluesky.rs", "r") as f:
    text = f.read()

text = re.sub(
    r"(viewer_repost:(.*?)\n\s*})",
    r"\1\n        community_id: None,\n        community_name: None,\n        title: None,\n        upvote_count: None,\n        downvote_count: None,\n    }",
    text,
    flags=re.DOTALL
)

with open("bytescape/src-tauri/src/connectors/bluesky.rs", "w") as f:
    f.write(text)
