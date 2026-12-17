use std::path::{Path, PathBuf};

use anyhow::{Context, Error};
use mdbook_preprocessor::book::{Book, BookItem};
use mdbook_preprocessor::{Preprocessor, PreprocessorContext};

pub struct ExerciseLinker;

impl ExerciseLinker {
    pub fn new() -> ExerciseLinker {
        ExerciseLinker
    }
}

impl Preprocessor for ExerciseLinker {
    fn name(&self) -> &str {
        "exercise-linker"
    }

    fn run(&self, ctx: &PreprocessorContext, mut book: Book) -> Result<Book, Error> {
        let root_url: String = ctx
            .config
            .get("preprocessor.exercise-linker.exercise_root_url")
            .context("Failed to get `exercise_root_url`")?
            .context("`exercise_root_url` is not set")?;

        // Optional local exercise directory, relative to the book root. When
        // set, pages without a matching exercise directory get no link.
        let exercise_dir: Option<PathBuf> = ctx
            .config
            .get::<String>("preprocessor.exercise-linker.exercise_dir")
            .context("Failed to get `exercise_dir`")?
            .map(|dir| ctx.root.join(dir));

        book.items.iter_mut().for_each(|i| {
            process_book_item(i, &ctx.renderer, &root_url, exercise_dir.as_deref())
        });
        Ok(book)
    }

    fn supports_renderer(&self, _renderer: &str) -> mdbook_preprocessor::errors::Result<bool> {
        Ok(true)
    }
}

fn process_book_item(
    item: &mut BookItem,
    renderer: &str,
    root_url: &str,
    exercise_dir: Option<&Path>,
) {
    match item {
        BookItem::Chapter(chapter) => {
            chapter.sub_items.iter_mut().for_each(|item| {
                process_book_item(item, renderer, root_url, exercise_dir);
            });

            let Some(source_path) = &chapter.source_path else {
                return;
            };
            let source_path = source_path.display().to_string();

            // Ignore non-exercise chapters
            if !source_path.chars().take(2).all(|c| c.is_digit(10)) {
                return;
            }

            let exercise_path = source_path.strip_suffix(".md").unwrap();

            // Ignore pages that have no exercise, such as chapter intros
            if exercise_dir.is_some_and(|dir| !dir.join(exercise_path).is_dir()) {
                return;
            }

            let link = format!(
                "\nThe exercise for this section is located in [`{exercise_path}`]({}/{exercise_path})\n",
                root_url
            );

            // If the chapter already has an `## Exercise` section, insert the
            // link into it instead of adding a second, duplicate heading.
            if let Some(idx) = exercise_heading_end(&chapter.content) {
                chapter.content.insert_str(idx, &link);
            } else {
                chapter.content.push_str(&format!("\n## Exercise\n{link}"));
            }

            if renderer == "pandoc" {
                chapter.content.push_str("`\\newpage`{=latex}\n");
            }
        }
        BookItem::Separator => {}
        BookItem::PartTitle(_) => {}
    }
}

/// Returns the byte offset just after an existing `## Exercise` heading line,
/// or `None` if the chapter has no such heading.
fn exercise_heading_end(content: &str) -> Option<usize> {
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        if line.trim_end() == "## Exercise" {
            return Some(offset + line.len());
        }
        offset += line.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdbook_preprocessor::book::Chapter;

    const ROOT: &str = "https://example.com/exercises";

    fn process(path: &str, content: &str, exercise_dir: Option<&Path>) -> String {
        let mut item = BookItem::Chapter(Chapter::new("Test", content.into(), path, vec![]));
        process_book_item(&mut item, "html", ROOT, exercise_dir);
        match item {
            BookItem::Chapter(chapter) => chapter.content,
            _ => unreachable!(),
        }
    }

    #[test]
    fn links_every_numbered_page_without_exercise_dir() {
        let content = process("02_basics/00_README.md", "# Intro\n", None);
        assert!(content.contains("(https://example.com/exercises/02_basics/00_README)"));
    }

    #[test]
    fn skips_pages_whose_exercise_does_not_exist() {
        let dir = std::env::temp_dir().join(format!("exercise-linker-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("02_basics/03_structs")).unwrap();

        let intro = "# Chapter 2\n\n## Exercises\n\nSee `exercises/02_basics`.\n";
        assert_eq!(process("02_basics/00_README.md", intro, Some(&dir)), intro);

        let section = process("02_basics/03_structs.md", "# Structs\n", Some(&dir));
        assert!(section.contains("(https://example.com/exercises/02_basics/03_structs)"));

        std::fs::remove_dir_all(dir).unwrap();
    }
}
