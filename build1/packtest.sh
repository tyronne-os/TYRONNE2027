TEST=1 BREAK="$*" bash pack.sh > pack.log 2>&1; echo "exit $?" >> pack.log
