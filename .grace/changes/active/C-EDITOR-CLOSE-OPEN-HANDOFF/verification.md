# Individual Close during an external open

The installed Windows baseline reached the native pending-attachment phase after ordinary CLI delivery. The physical Close token was accepted and the native mutation freeze returned `MT_EDITOR_CLOSE_BUSY`. No session removal or native destruction ran. The individual external delivery later timed out.

The native regression suite exercises a retained attachment during successful retirement, a reserved claim across failed finalization, pending decline and expiry during retirement, and the existing individual Close and global Quit guards. It checks the exact old ticket and lifetime, the surviving editor, and a single transferable external input. The GRACE target and final commands also select the existing Close, Quit and open ownership suites.

The candidate still requires the installed physical Close replay. Its receipt must identify the original recipient, surviving native editor, exactly one successful retry, unchanged fixture bytes, and cleanup.
