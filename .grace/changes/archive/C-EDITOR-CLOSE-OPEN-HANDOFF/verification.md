# Individual Close during an external open

The installed Windows baseline reached the native pending-attachment phase after ordinary CLI delivery. The physical Close token was accepted and the native mutation freeze returned `MT_EDITOR_CLOSE_BUSY`. No session removal or native destruction ran. The individual external delivery later timed out.

The native regression suite exercises a retained attachment during successful retirement, a reserved claim across failed finalization, pending decline and expiry during retirement, and the existing individual Close and global Quit guards. It checks the exact old ticket and lifetime, the surviving editor, and a single transferable external input. The GRACE target and final commands also select the existing Close, Quit and open ownership suites.

The candidate required a physical Close replay on the installed application. Its receipt must identify the original recipient, surviving native editor, exactly one successful retry, unchanged fixture bytes, and cleanup.


## Closing evidence

The installed Windows x64 replay on `55c978bd805b36eac77ef89fd73c304d148ecdac` (executable SHA-256 `098c6b921d5657478b9c40ac9bc319cdab1394490d9e84e42efbcccf6e65b55a`) verified that physical Alt+F4 retired the original editor while its external open was pending. The surviving editor opened the document after exactly one native retry. The fixture bytes were unchanged. The application exited, the test installation and profile links were removed, and the build relay was restored.

GRACE target and final validation passed on that revision with command execution enabled. Both ran the native close/open handoff, open ownership and close/Quit suites. The installed replay and passing native suites close the approved plan.
