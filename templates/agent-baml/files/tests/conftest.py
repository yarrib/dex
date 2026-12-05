"""Shared test setup: no tracing, no network."""

import mlflow


def pytest_configure(config):
    # Unit tests shouldn't write traces to a local MLflow store.
    mlflow.tracing.disable()
