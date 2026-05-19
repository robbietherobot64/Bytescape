import re

with open("bytescape/src-tauri/src/commands/import.rs", "r") as f:
    text = f.read()

text = re.sub(
    r"(\s*community_id: None,\n\s*community_name: None,\n\s*title: None,\n\s*upvote_count: None,\n\s*downvote_count: None,\n)",
    "",
    text
)

with open("bytescape/src-tauri/src/commands/import.rs", "w") as f:
    f.write(text)
