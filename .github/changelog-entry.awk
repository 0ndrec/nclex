# Prints the body of one version's entry in CHANGELOG.md (Keep a Changelog):
# the lines after `## [<v>]` up to the next `## ` heading.
# Usage: awk -v v=0.1.0 -f .github/changelog-entry.awk CHANGELOG.md
/^## / {
    if (found) exit
    if (index($0, "## [" v "]") == 1) { found = 1; next }
}
found { print }
