"""ARH local benchmark: 12 tasks in 6 categories. Each task: files to seed, a prompt, and a Python
verifier run in the task folder (raises AssertionError on failure). Verifiers live here, never in the
agent's workspace, so the agent cannot edit them."""

TASKS = [
    # ---------------- Config edits
    dict(id="config-retry", category="Config edit",
         prompt="Update config.json so `retries` is 3. Keep every other field and keep it valid JSON.",
         files={"config.json": '{\n  "service": "arh-api",\n  "port": 8080,\n  "retries": 0\n}\n'},
         verify="""
import json
j = json.load(open('config.json'))
assert j['retries'] == 3, f"retries={j['retries']}"
assert j['port'] == 8080 and j['service'] == 'arh-api', 'other fields changed'
"""),
    dict(id="env-port", category="Config edit",
         prompt="In the .env file change PORT to 8080 and add a new line LOG_LEVEL=info. Keep DB_HOST as it is.",
         files={".env": "PORT=3000\nDB_HOST=localhost\n"},
         verify="""
kv = dict(l.strip().split('=', 1) for l in open('.env') if '=' in l)
assert kv.get('PORT') == '8080', kv
assert kv.get('LOG_LEVEL') == 'info', kv
assert kv.get('DB_HOST') == 'localhost', kv
"""),
    # ---------------- Bug fixes
    dict(id="py-mean-bug", category="Bug fix",
         prompt="stats.py has a bug: mean([2, 4, 6]) does not return 4. Fix the mean function.",
         files={"stats.py": "def mean(xs):\n    return sum(xs) / (len(xs) - 1)\n"},
         verify="""
import importlib, stats
importlib.reload(stats)
assert stats.mean([2, 4, 6]) == 4, stats.mean([2, 4, 6])
assert stats.mean([5]) == 5
"""),
    dict(id="js-even-sum", category="Bug fix",
         prompt="Fix the bug in math.js so sumEven adds the EVEN numbers, not the odd ones. `node math.js` should print 12.",
         files={"math.js": "function sumEven(nums) {\n  return nums.filter(n => n % 2 === 1).reduce((a, b) => a + b, 0);\n}\nconsole.log(sumEven([1, 2, 3, 4, 5, 6]));\n"},
         verify="""
import subprocess
out = subprocess.run(['node', 'math.js'], capture_output=True, text=True, timeout=30).stdout.strip()
assert out == '12', f'node printed {out!r}'
"""),
    dict(id="py-mutable-default", category="Bug fix",
         prompt="cart.py: calling add_item twice without a bag leaks items between calls (add_item('a') then add_item('b') returns ['a', 'b']). Fix it so each call without a bag starts with an empty list.",
         files={"cart.py": "def add_item(item, bag=[]):\n    bag.append(item)\n    return bag\n"},
         verify="""
import cart
assert cart.add_item('a') == ['a']
assert cart.add_item('b') == ['b'], 'state leaks between calls'
assert cart.add_item('c', ['x']) == ['x', 'c']
"""),
    # ---------------- Multi-file refactors
    dict(id="version-bump", category="Multi-file refactor",
         prompt="Bump the version from 0.1.0 to 0.2.0 everywhere it appears: VERSION, README.md and package.json.",
         files={"VERSION": "0.1.0\n", "README.md": "# Demo\nVersion: 0.1.0\n",
                "package.json": '{\n  "name": "demo",\n  "version": "0.1.0"\n}\n'},
         verify="""
import json
assert open('VERSION').read().strip() == '0.2.0'
r = open('README.md').read()
assert '0.2.0' in r and '0.1.0' not in r, r
assert json.load(open('package.json'))['version'] == '0.2.0'
"""),
    dict(id="rename-function", category="Multi-file refactor",
         prompt="Rename the function calc_total to compute_total in lib.py and update every caller (app.py). The program must still work.",
         files={"lib.py": "def calc_total(items):\n    return sum(items)\n",
                "app.py": "from lib import calc_total\n\n\ndef main():\n    return calc_total([10, 20])\n\n\nif __name__ == '__main__':\n    print(main())\n"},
         verify="""
import importlib, lib, app
importlib.reload(lib); importlib.reload(app)
assert hasattr(lib, 'compute_total'), 'compute_total missing'
assert app.main() == 30
src = open('lib.py').read() + open('app.py').read()
assert 'calc_total' not in src, 'old name still present'
"""),
    # ---------------- Features
    dict(id="slugify", category="New feature",
         prompt="Implement slugify(text) in text_utils.py: lowercase, trim, replace every run of non-alphanumeric characters with a single '-', and strip leading/trailing '-'. Example: '  Hello, World! ' -> 'hello-world'.",
         files={"text_utils.py": "def slugify(text):\n    raise NotImplementedError\n"},
         verify="""
from text_utils import slugify
assert slugify('  Hello, World! ') == 'hello-world'
assert slugify('ARH -- v0.2 Release') == 'arh-v0-2-release'
assert slugify('---') == ''
"""),
    dict(id="cli-name-arg", category="New feature",
         prompt="greet.py always prints 'Hello, World'. Add an optional --name argument (default World) so `python greet.py --name Raj` prints 'Hello, Raj'.",
         files={"greet.py": "def main():\n    print('Hello, World')\n\n\nif __name__ == '__main__':\n    main()\n"},
         verify="""
import subprocess, sys
a = subprocess.run([sys.executable, 'greet.py', '--name', 'Raj'], capture_output=True, text=True, timeout=30).stdout.strip()
b = subprocess.run([sys.executable, 'greet.py'], capture_output=True, text=True, timeout=30).stdout.strip()
assert a == 'Hello, Raj', a
assert b == 'Hello, World', b
"""),
    # ---------------- Data tasks
    dict(id="csv-summary", category="Data processing",
         prompt="Read sales.csv and write summary.json: a JSON object mapping each region to its total amount (numbers, not strings).",
         files={"sales.csv": "region,amount\nNorth,100\nSouth,250\nNorth,50\nEast,75\nSouth,25\n"},
         verify="""
import json
s = json.load(open('summary.json'))
assert s == {'North': 150, 'South': 275, 'East': 75}, s
"""),
    dict(id="log-errors", category="Data processing",
         prompt="Count the ERROR lines in app.log and write just that number to errors.txt.",
         files={"app.log": "INFO start\nERROR db timeout\nWARN slow\nERROR disk full\nINFO ok\nERROR db timeout\n"},
         verify="""
assert open('errors.txt').read().strip() == '3', open('errors.txt').read()
"""),
    # ---------------- File operations
    dict(id="organize-files", category="File operations",
         prompt="Tidy this folder: move every .txt file into a new folder named docs, and delete every .log file. Leave other files alone.",
         files={"a.txt": "a\n", "b.txt": "b\n", "c.log": "x\n", "d.log": "y\n", "keep.md": "keep\n"},
         verify="""
import os
assert sorted(os.listdir('docs')) == ['a.txt', 'b.txt'], os.listdir('docs')
left = sorted(f for f in os.listdir('.') if os.path.isfile(f))
assert left == ['keep.md'], left
"""),
]
