"""Failure-only budgets for the wheel job and its nested command owners."""

JOB_MINUTES = 150
WINDOWS_JUST_SECONDS = 600
BUILD_SECONDS = 1200
CHECK_SECONDS = 1800
# An arithmetic allowance, not a cumulative timer across separate CI steps.
# The job timeout is their enforced outer failure-only backstop.
OTHER_SETUP_UPLOAD_ALLOWANCE_SECONDS = 300
CLEANUP_SECONDS = 300
VENV_SECONDS = 120
INSTALL_SECONDS = 300
CHECK_CHILD_SECONDS = 120
CHECK_CHILD_SUM = VENV_SECONDS + 3 * INSTALL_SECONDS + 3 * CHECK_CHILD_SECONDS
SDIST_CHECK_SUM = VENV_SECONDS + INSTALL_SECONDS + CHECK_CHILD_SECONDS
JOB_SECONDS = JOB_MINUTES * 60


def validate():
    if CHECK_SECONDS <= CHECK_CHILD_SUM + CLEANUP_SECONDS:
        raise ValueError("wheel check backstop does not contain its children and cleanup")
    total = (WINDOWS_JUST_SECONDS + 4 * BUILD_SECONDS + SDIST_CHECK_SUM
             + CHECK_SECONDS + OTHER_SETUP_UPLOAD_ALLOWANCE_SECONDS + CLEANUP_SECONDS)
    if JOB_SECONDS <= total:
        raise ValueError("wheel job backstop does not contain its stages and cleanup")
