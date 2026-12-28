"""kars (the pyKaRS distribution): the Python client of KaRS, the Kappa tools
in Rust. A copy of kappy, the client of the Kappa tools (KaSim), under its
own name so that both can be installed together: `import kars` in place of
`import kappy`, same API. A platform wheel bundles the Rust agents.

This module provides a set of python tools for using the KaSim tools locally (KappaStd).
The REST server functionnality is not supported anymore.
"""

try:
    from ._version import __version__
except ImportError:  # a source checkout: hatch_build.py writes _version.py
    __version__ = 'unknown'

from .kappa_common import *
from .kappa_graph import *
from .kappa_std import *
