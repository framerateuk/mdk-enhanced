# runs.sh NAME STEPS ...: up to three test runs at once, in ../mdk-test-NAME; what matters of their logs
while [ $# -gt 1 ]; do
  MDK_DIR=mdk-test-$1 MDK_SIZE=${MDK_SIZE:-1280x800} sh run_test.sh "$2" ${T:-50} > ../mdk-test-$1/out.txt 2>&1 & 
  names="$names $1"; shift 2; sleep 1
done; wait
for d in $names; do echo "== $d"; grep -a "triangles\|panic\|a second\|test:\|ended\|stopped\|other code\|peek" ../mdk-test-$d/out.txt | sed 's/a frame:.*made; //; s/view.*; triangles/triangles/' | cut -c1-330; done
