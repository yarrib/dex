"""Shared test setup: no tracing, no network."""

import mlflow
import pydantic_ai.models


def pytest_configure(config):
    # Unit tests shouldn't write traces to a local MLflow store...
    mlflow.tracing.disable()
    # ...or reach a real model: only test models (FunctionModel/TestModel) may run.
    pydantic_ai.models.ALLOW_MODEL_REQUESTS = False
