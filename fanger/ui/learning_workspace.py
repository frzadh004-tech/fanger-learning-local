"""Split-pane course and lesson workspace for guided learning."""

from __future__ import annotations

from collections.abc import Callable

from rich.markup import escape
from textual.app import ComposeResult
from textual.containers import Horizontal, Vertical, VerticalScroll
from textual.screen import ModalScreen
from textual.widgets import Button, Input, Markdown, OptionList, Static, TextArea
from textual.widgets.option_list import Option

from fanger.agent.python_lab import install_python_packages, run_python
from fanger.storage.learning import Course, Lesson


class LearningWorkspace(ModalScreen[None]):
    """Browse course lessons, study content, run safe examples and take quizzes."""

    CSS = """
    LearningWorkspace { align: center middle; }
    #learning-shell { width: 100%; height: 100%; border: round $primary; background: $surface; }
    #learning-nav { width: 24%; border-right: solid $border; padding: 1; }
    #learning-nav-title { height: 2; text-style: bold; }
    #learning-lesson-list { height: 1fr; }
    #learning-main { width: 1fr; padding: 0 1; }
    #learning-study-row { height: 1fr; }
    #learning-lesson-panel, #learning-lab-panel { width: 1fr; padding: 0 1; }
    #learning-lesson-panel { border-right: solid $border; }
    #learning-heading { height: 2; text-style: bold; }
    #learning-content-scroll { height: 1fr; }
    #learning-content { height: auto; }
    #learning-practice { height: 1fr; min-height: 2; overflow-y: auto; }
    #learning-code-label { height: 1; color: $text-muted; }
    #learning-code { height: 6; min-height: 4; border: round $border; }
    #learning-output { height: 4; min-height: 3; overflow-y: auto; border: round $border; padding: 0 1; }
    #learning-packages { height: 3; }
    #learning-actions {
        layout: grid;
        grid-size: 4 1;
        grid-columns: 1fr 1fr 1fr 1fr;
        height: 3;
    }
    #learning-actions Button { width: 1fr; min-width: 1; }
    #package-approval { width: 70%; height: auto; padding: 1; border: round $warning; background: $surface; }
    """

    def __init__(
        self,
        course: Course,
        lessons: list[Lesson],
        selected_lesson_id: str | None,
        *,
        on_lesson_selected: Callable[[str], None],
        on_quiz: Callable[[str], None],
    ) -> None:
        super().__init__()
        self.course = course
        self.lessons = lessons
        self.selected_lesson_id = selected_lesson_id
        self.on_lesson_selected = on_lesson_selected
        self.on_quiz = on_quiz

    def compose(self) -> ComposeResult:
        with Horizontal(id="learning-shell"):
            with Vertical(id="learning-nav"):
                yield Static(escape(self.course.title), id="learning-nav-title", markup=False)
                options = [
                    Option(
                        f"{lesson.position + 1}. {lesson.title} · {lesson.estimated_minutes} min",
                        id=lesson.id,
                    )
                    for lesson in self.lessons
                ]
                yield OptionList(*options, id="learning-lesson-list")
            with Vertical(id="learning-main"):
                with Horizontal(id="learning-study-row"):
                    with Vertical(id="learning-lesson-panel"):
                        yield Static(id="learning-heading", markup=False)
                        yield VerticalScroll(Markdown(id="learning-content"), id="learning-content-scroll")
                    with Vertical(id="learning-lab-panel"):
                        yield Static("Programming practice", id="learning-code-label")
                        yield Static(id="learning-practice", markup=False)
                        yield TextArea(id="learning-code", language="python", soft_wrap=True)
                        yield Input(placeholder="Packages to install (comma-separated, approval required)", id="learning-packages")
                        yield Static("Run output will appear here.", id="learning-output", markup=False)
                        with Horizontal(id="learning-actions"):
                            yield Button("Run", id="learning-run", variant="primary")
                            yield Button("Packages", id="learning-install")
                            yield Button("Quiz", id="learning-quiz")
                            yield Button("Close", id="learning-close")

    def on_mount(self) -> None:
        options = self.query_one("#learning-lesson-list", OptionList)
        if self.lessons:
            index = next(
                (
                    index
                    for index, lesson in enumerate(self.lessons)
                    if lesson.id == self.selected_lesson_id
                ),
                0,
            )
            options.highlighted = index
            self._show_lesson(self.lessons[index])
        self.query_one("#learning-lesson-list", OptionList).focus()

    def on_option_list_option_selected(self, event: OptionList.OptionSelected) -> None:
        lesson = next((item for item in self.lessons if item.id == event.option.id), None)
        if lesson is not None:
            self.selected_lesson_id = lesson.id
            self._show_lesson(lesson)
            self.on_lesson_selected(lesson.id)

    def on_option_list_option_highlighted(self, event: OptionList.OptionHighlighted) -> None:
        lesson = next((item for item in self.lessons if item.id == event.option.id), None)
        if lesson is not None:
            self.selected_lesson_id = lesson.id
            self._show_lesson(lesson)
            self.on_lesson_selected(lesson.id)

    def on_button_pressed(self, event: Button.Pressed) -> None:
        if event.button.id == "learning-close":
            self.dismiss(None)
        elif event.button.id == "learning-quiz" and self.selected_lesson_id:
            self.on_quiz(self.selected_lesson_id)
        elif event.button.id == "learning-run":
            self.run_worker(self._run_code(), name="python-learning-lab", exit_on_error=False)
        elif event.button.id == "learning-install":
            self.run_worker(self._install_packages(), name="python-learning-packages", exit_on_error=False)

    async def _run_code(self) -> None:
        code = self.query_one("#learning-code", TextArea).text
        output = self.query_one("#learning-output", Static)
        output.update("Running in an isolated Python environment…")
        try:
            result = await run_python(code, course_id=self.course.id)
        except (OSError, RuntimeError, ValueError) as error:
            result = f"Could not run Python: {error}"
        output.update(result)

    async def _install_packages(self) -> None:
        packages_input = self.query_one("#learning-packages", Input)
        packages = [item.strip() for item in packages_input.value.split(",") if item.strip()]
        if not packages:
            self.query_one("#learning-output", Static).update("Enter package names first.")
            return
        approval = PackageApprovalScreen(packages)
        approved = await self.app.push_screen_wait(approval)
        if not approved:
            self.query_one("#learning-output", Static).update("Package installation cancelled.")
            return
        output = self.query_one("#learning-output", Static)
        output.update("Installing approved packages inside the isolated lab…")
        try:
            result = await install_python_packages(packages, course_id=self.course.id)
        except (OSError, RuntimeError, ValueError) as error:
            result = f"Could not install packages: {error}"
        output.update(result)

    def _show_lesson(self, lesson: Lesson) -> None:
        heading = self.query_one("#learning-heading", Static)
        heading.update(f"Lesson {lesson.position + 1}: {lesson.title} · {lesson.estimated_minutes} min")
        content = [
            f"## {lesson.title}",
            "",
            lesson.content or "This lesson does not have generated material yet.",
            "",
            "### Learning objectives",
            *[f"- {objective}" for objective in lesson.objectives],
        ]
        self.query_one("#learning-content", Markdown).update("\n".join(content))
        code = self.query_one("#learning-code", TextArea)
        code.text = lesson.code_example
        self.query_one("#learning-packages", Input).value = ", ".join(lesson.packages)
        has_code = bool(lesson.code_example.strip())
        self.query_one("#learning-code-label", Static).update(
            "Runnable Python example" if has_code else "Practice"
        )
        self.query_one("#learning-practice", Static).update(
            "Run this example and compare the output with the lesson."
            if has_code
            else "Use the lesson examples to complete the short knowledge check."
        )
        code.display = has_code
        self.query_one("#learning-run", Button).disabled = not has_code
        self.query_one("#learning-install", Button).disabled = not has_code
        self.query_one("#learning-packages", Input).display = has_code
        self.query_one("#learning-output", Static).display = has_code


class PackageApprovalScreen(ModalScreen[bool]):
    """Require explicit approval before downloading and installing packages."""

    def __init__(self, packages: list[str]) -> None:
        super().__init__()
        self.packages = packages

    def compose(self) -> ComposeResult:
        with Vertical(id="package-approval"):
            yield Static(
                "Install these Python packages in this course's isolated lab?\n"
                + ", ".join(escape(package) for package in self.packages)
                + "\nThe package installer needs internet access; lesson runs do not.",
                markup=False,
            )
            with Horizontal():
                yield Button("Approve install", id="package-approve", variant="warning")
                yield Button("Cancel", id="package-cancel")

    def on_button_pressed(self, event: Button.Pressed) -> None:
        if event.button.id == "package-approve":
            self.dismiss(True)
        elif event.button.id == "package-cancel":
            self.dismiss(False)
